//! Canonical `@reddb-io/design-system` GPUI view for Redcode Desktop — 1:1 visual, chrome,
//! and icon parity with `packages/app/src/` using zero hardcoded colors.

use crate::app::{
    CycleAgent, CycleAgentReverse, EnterShellMode, ExitShellMode, InterruptSession,
    NewDraftSession, PromptHistoryNext, PromptHistoryPrev, RedcodeDesktop, RefreshAll,
    ReopenClosedTab, SendPrompt, SendPromptAlternate, ToggleAutoApprove, ToggleSidebar,
    ToggleThreadSearch, ToggleWorkbench,
};
use crate::composer::{
    ComposerMode, ComposerPopup, agent_mode_description, agent_series_role, detect_composer_popup,
    filter_mentions, filter_slash_commands, primary_writing_modes,
};
use crate::engine::format_elapsed_ms;
use crate::icons::{
    GhostMenuItem, RcIcon, capitalize_first, ghost_chip_dropdown, ghost_chip_dropdown_with_suffix,
    ghost_icon_dropdown, icon_button, icon_button_with_count,
};
use crate::markdown::render_markdown_body;
use crate::timeline_tools::render_specialized_tool_step;
use crate::state::{
    AgentsView, ConnectionState, InspectorTab, Page, SettingsSection, SidebarMode, TimelineEntry,
    compute_context_percent, directory_basename, format_relative_age, group_sessions_by_project,
    monogram, online_worker_count, project_timeline, session_display_title, summarize_todos,
    truncate_chars,
};
use redcode_client::{ModelRef, PromptDelivery, SessionMessage};
use reddb_design_system_gpui::{
    Appearance, ControlSize, Scheme, TextRole,
    app::{CommandPalette, OpenCommandPalette, SidebarPanel, SplitView},
    base::{
        Alert, Badge, Button, ButtonVariant, Card, EmptyState, Eyebrow, StatusIndicator, Text,
        Tone,
    },
    gpui::{
        component::{
            Disableable as _, Selectable as _, Sizable as _, Size, TitleBar,
            button::{Button as KitButton, ButtonVariants as _},
            input::Textarea,
        },
        prelude::FluentBuilder as _,
        *,
    },
};

impl Render for RedcodeDesktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = self.skin.clone();
        let palette_actions = self.build_palette_actions(cx);
        let palette_entity = cx.entity().downgrade();
        let titlebar = self.render_titlebar(&a, cx);
        let body = self.render_application_workspace(&a, window, cx);

        a.canvas()
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|app, _: &SendPrompt, window, cx| {
                app.send_prompt(window, cx);
            }))
            .on_action(cx.listener(|app, _: &SendPromptAlternate, window, cx| {
                app.send_prompt_with_alternate(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &RefreshAll, window, cx| {
                app.refresh_all(window, cx);
            }))
            .on_action(cx.listener(|app, _: &NewDraftSession, window, cx| {
                app.open_new_session_draft(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleSidebar, _, cx| {
                app.toggle_sidebar(cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleWorkbench, _, cx| {
                app.toggle_inspector(cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleAutoApprove, window, cx| {
                app.toggle_auto_approve(window, cx);
            }))
            .on_action(cx.listener(|app, _: &EnterShellMode, window, cx| {
                app.enter_shell_mode(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ExitShellMode, _, cx| {
                app.exit_shell_mode(cx);
            }))
            .on_action(cx.listener(|app, _: &CycleAgent, window, cx| {
                app.cycle_active_agent(false, window, cx);
            }))
            .on_action(cx.listener(|app, _: &CycleAgentReverse, window, cx| {
                app.cycle_active_agent(true, window, cx);
            }))
            .on_action(cx.listener(|app, _: &ReopenClosedTab, window, cx| {
                app.reopen_closed_tab(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleThreadSearch, _, cx| {
                app.thread_search_open = !app.thread_search_open;
                if !app.thread_search_open {
                    app.thread_search_match_index = 0;
                }
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &PromptHistoryPrev, window, cx| {
                app.prompt_history_prev(window, cx);
            }))
            .on_action(cx.listener(|app, _: &PromptHistoryNext, window, cx| {
                app.prompt_history_next(window, cx);
            }))
            .on_action(cx.listener(|app, _: &OpenCommandPalette, _, cx| {
                app.palette_open = !app.palette_open;
                cx.notify();
            }))
            .on_action(cx.listener(|app, _: &InterruptSession, window, cx| {
                if app.palette_open {
                    app.palette_open = false;
                    cx.notify();
                } else if app.intelligence_dialog_open {
                    app.intelligence_dialog_open = false;
                    cx.notify();
                } else if app.goal_dialog_open {
                    app.goal_dialog_open = false;
                    cx.notify();
                } else if app.thread_search_open {
                    app.thread_search_open = false;
                    app.thread_search_match_index = 0;
                    cx.notify();
                } else if app.composer_mode == ComposerMode::Shell {
                    app.exit_shell_mode(cx);
                } else if app.editing_queue_item_id.is_some() {
                    app.editing_queue_item_id = None;
                    app.composer_input
                        .update(cx, |f, cx| f.set_value("", window, cx));
                    app.status_banner = None;
                    cx.notify();
                } else {
                    app.stop_or_take_back(window, cx);
                }
            }))
            .child(titlebar)
            .when_some(self.status_banner.clone(), |root, msg| {
                root.child(self.render_status_banner(&a, msg, cx))
            })
            .child(div().flex_1().min_h_0().w_full().child(body))
            .child(self.render_debug_bottom_bar(&a, cx))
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
    fn render_titlebar(&self, a: &Appearance, cx: &mut Context<Self>) -> TitleBar {
        let p = a.palette();
        let scheme_tip = match a.scheme() {
            Scheme::Dark => "Switch to Light theme",
            Scheme::Light => "Switch to Dark theme",
        };
        let back_disabled = !self.can_go_back();
        let fwd_disabled = !self.can_go_forward();

        // Build titlebar session tabs directly in the top bar (1:1 with RedCode Desktop).
        let tab_ids: Vec<String> = self
            .open_tabs
            .iter()
            .filter(|id| self.sessions.iter().any(|s| &s.id == *id))
            .cloned()
            .collect();

        let mut tab_strip = div()
            .flex_1()
            .min_w_0()
            .ml(px(4.))
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_hidden();

        for (idx, id) in tab_ids.iter().enumerate() {
            let Some(session) = self.sessions.iter().find(|s| &s.id == id) else {
                continue;
            };
            let active =
                self.page == Page::Threads && self.selected_session_id.as_deref() == Some(id.as_str());
            let busy = self.active_sessions.contains(id)
                || (self.selected_session_id.as_deref() == Some(id.as_str())
                    && self.active_session.sending);
            let title = truncate_chars(&session_display_title(session), 22);
            let proj_mono = monogram(&directory_basename(&session.location.directory));
            let sid_select = id.clone();
            let sid_close = id.clone();

            tab_strip = tab_strip.child(
                div()
                    .h(px(28.))
                    .max_w(px(196.))
                    .min_w(px(76.))
                    .px(px(2.))
                    .rounded(a.radius())
                    .border_1()
                    .border_color(if active {
                        p.border.gpui()
                    } else {
                        transparent_black()
                    })
                    .bg(if active {
                        p.canvas.gpui()
                    } else {
                        transparent_black()
                    })
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        KitButton::new(SharedString::from(format!("tb-tab-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .toggled(active)
                            .flex_1()
                            .min_w_0()
                            .h(px(24.))
                            .px(px(6.))
                            .rounded(a.radius())
                            .accessibility_label(title.clone())
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.page = Page::Threads;
                                app.select_session(sid_select.clone(), window, cx);
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .size(px(16.))
                                            .flex_none()
                                            .rounded(px(3.))
                                            .bg(p.raised.gpui())
                                            .border_1()
                                            .border_color(p.border.gpui())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                div()
                                                    .text_size(px(9.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(if active {
                                                        p.ink.gpui()
                                                    } else {
                                                        p.muted.gpui()
                                                    })
                                                    .child(proj_mono),
                                            ),
                                    )
                                    .when(busy, |row| {
                                        row.child(
                                            div()
                                                .size(px(5.))
                                                .flex_none()
                                                .rounded_full()
                                                .bg(p.success.gpui()),
                                        )
                                    })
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
                                            .text_color(if active {
                                                p.ink.gpui()
                                            } else {
                                                p.muted.gpui()
                                            })
                                            .whitespace_nowrap()
                                            .child(title),
                                    ),
                            ),
                    )
                    .when(active, |row| {
                        row.child(
                            KitButton::new(SharedString::from(format!("tb-tab-close-{idx}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .size(px(18.))
                                .p_0()
                                .rounded(a.radius())
                                .text_color(p.muted.gpui())
                                .accessibility_label("Close tab")
                                .tooltip("Close tab")
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    cx.stop_propagation();
                                    app.close_tab(&sid_close, window, cx);
                                }))
                                .child(RcIcon::Close.render(px(11.))),
                        )
                    }),
            );
        }

        let active_tab_move = if self.page == Page::Threads && tab_ids.len() > 1 {
            self.selected_session_id
                .as_deref()
                .and_then(|sid| tab_ids.iter().position(|id| id == sid))
                .map(|pos| (tab_ids[pos].clone(), pos, tab_ids.len()))
        } else {
            None
        };

        tab_strip = tab_strip
            .when_some(active_tab_move, |row, (sid, pos, len)| {
                let sid_left = sid.clone();
                let sid_right = sid;
                row.child(div().mx(px(2.)).w(px(1.)).h(px(14.)).bg(p.border.gpui()))
                    .child(icon_button(
                        a,
                        "tb-tab-move-left",
                        RcIcon::ArrowLeft,
                        "Move tab left",
                        false,
                        pos == 0,
                        cx.listener(move |app, _, _, cx| {
                            app.move_open_tab(sid_left.clone(), -1, cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-tab-move-right",
                        RcIcon::ArrowRight,
                        "Move tab right",
                        false,
                        pos + 1 >= len,
                        cx.listener(move |app, _, _, cx| {
                            app.move_open_tab(sid_right.clone(), 1, cx);
                        }),
                    ))
            })
            .child(icon_button(
                a,
                "tb-new-session",
                RcIcon::Plus,
                "New session draft (Ctrl+N)",
                self.page == Page::NewSession,
                false,
                cx.listener(|app, _, window, cx| {
                    app.open_new_session_draft(window, cx);
                }),
            ))
            .when(!self.closed_tabs.is_empty(), |row| {
                row.child(icon_button(
                    a,
                    "tb-reopen-tab",
                    RcIcon::ChevronDown,
                    "Reopen recently closed tab (Ctrl+Shift+T)",
                    false,
                    false,
                    cx.listener(|app, _, window, cx| {
                        app.reopen_closed_tab(window, cx);
                    }),
                ))
            });

        TitleBar::new()
            .h(px(38.))
            .bg(p.sunken.gpui())
            .border_color(p.border.gpui())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(div().px(px(6.)).flex_none().child(a.brand_mark()))
                    .child(icon_button(
                        a,
                        "tb-sidebar",
                        if self.sidebar_open {
                            RcIcon::LayoutLeftFull
                        } else {
                            RcIcon::LayoutLeft
                        },
                        "Toggle sidebar",
                        self.sidebar_open,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.toggle_sidebar(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-back",
                        RcIcon::ArrowLeft,
                        "Navigate back",
                        false,
                        back_disabled,
                        cx.listener(|app, _, window, cx| {
                            app.navigate_back(window, cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-forward",
                        RcIcon::ArrowRight,
                        "Navigate forward",
                        false,
                        fwd_disabled,
                        cx.listener(|app, _, window, cx| {
                            app.navigate_forward(window, cx);
                        }),
                    ))
                    .child(tab_strip),
            )
            .child(
                div()
                    .flex_none()
                    .mr_2()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(icon_button(
                        a,
                        "tb-palette",
                        RcIcon::Search,
                        "Command palette (Ctrl+K)",
                        self.palette_open,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.palette_open = true;
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-refresh",
                        RcIcon::Refresh,
                        "Refresh (Ctrl+R)",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.refresh_all(window, cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "tb-scheme",
                        RcIcon::Theme,
                        scheme_tip,
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.toggle_scheme(cx);
                        }),
                    )),
            )
    }

    fn render_status_banner(
        &self,
        a: &Appearance,
        msg: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let disconnected = matches!(self.connection, ConnectionState::Disconnected(_));
        div()
            .flex_none()
            .px(s.inset_md())
            .py(px(6.))
            .border_b_1()
            .border_color(a.palette().border.gpui())
            .bg(a.palette().sunken.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(s.gap_sm())
            .child(
                div().flex_1().min_w_0().child(
                    Alert::new(a, "workspace-status-banner", msg).tone(if disconnected {
                        Tone::Warning
                    } else {
                        Tone::Info
                    }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .when(disconnected, |row| {
                        row.child(
                            Button::new(
                                a,
                                "banner-start-daemon",
                                if self.starting_daemon {
                                    "Starting…"
                                } else {
                                    "Start Daemon"
                                },
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .disabled(self.starting_daemon)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_local_daemon(window, cx);
                            })),
                        )
                    })
                    .child(
                        Button::new(a, "banner-dismiss", "Dismiss")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.status_banner = None;
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_rail_tile(
        a: &Appearance,
        id: &'static str,
        label: &'static str,
        icon: RcIcon,
        active: bool,
        badge_count: usize,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let p = a.palette();
        let fg = if active { p.ink.gpui() } else { p.muted.gpui() };
        KitButton::new(id)
            .ghost()
            .compact()
            .with_size(Size::Small)
            .selected(active)
            .toggled(active)
            .w(px(46.))
            .h(px(46.))
            .p_0()
            .rounded(a.radius())
            .text_color(fg)
            .when(active, |el| el.bg(p.selected.gpui()))
            .accessibility_label(label)
            .tooltip(label)
            .on_click(on_click)
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(3.))
                    .when(active, |el| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(0.))
                                .top(px(6.))
                                .bottom(px(6.))
                                .w(px(2.))
                                .rounded_full()
                                .bg(p.ink.gpui()),
                        )
                    })
                    .child(icon.render(px(16.)))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(if active {
                                FontWeight::MEDIUM
                            } else {
                                FontWeight::NORMAL
                            })
                            .child(label),
                    )
                    .when(badge_count > 0, |el| {
                        let txt = if badge_count > 99 {
                            "99+".to_owned()
                        } else {
                            badge_count.to_string()
                        };
                        el.child(
                            div()
                                .absolute()
                                .top(px(2.))
                                .right(px(2.))
                                .px(px(4.))
                                .h(px(13.))
                                .rounded_full()
                                .bg(p.primary.gpui())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_size(px(9.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.on_primary.gpui())
                                        .child(txt),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    fn render_primary_rail(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let pending_count =
            self.active_session.permissions.len() + self.active_session.forms.len();
        let online_workers = self.workers.as_ref().map_or(0, online_worker_count);
        let running_agents = self.active_sessions.len();
        let is_help = self.page == Page::Connection
            && matches!(
                self.settings_section,
                SettingsSection::Shortcuts | SettingsSection::About
            );
        let is_settings = self.page == Page::Connection && !is_help;

        div()
            .id("redcode-primary-rail")
            .w(px(54.))
            .h_full()
            .flex_none()
            .bg(p.sunken.gpui())
            .border_r_1()
            .border_color(p.border.gpui())
            .py(px(6.))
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
                    .child(Self::render_rail_tile(
                        a,
                        "rail-home",
                        "Home",
                        RcIcon::Home,
                        matches!(self.page, Page::Home | Page::Threads | Page::NewSession),
                        pending_count,
                        cx.listener(|app, _, window, cx| {
                            if app.page == Page::Threads {
                                app.open_home_page(window, cx);
                            } else if app.selected_session_id.is_some() {
                                app.page = Page::Threads;
                                cx.notify();
                            } else {
                                app.open_new_session_draft(window, cx);
                            }
                        }),
                    ))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-server",
                        "Server",
                        RcIcon::Server,
                        self.page == Page::Workers,
                        online_workers,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Workers;
                            app.select_agents_view(AgentsView::Servers, window, cx);
                            cx.notify();
                        }),
                    ))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-agents",
                        "Agents",
                        RcIcon::Activity,
                        self.page == Page::Harnesses,
                        running_agents,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Harnesses;
                            let v = app.agents_view;
                            app.load_agents_view_data(v, window, cx);
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-settings",
                        "Settings",
                        RcIcon::Settings,
                        is_settings,
                        0,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Connection;
                            if matches!(
                                app.settings_section,
                                SettingsSection::Shortcuts | SettingsSection::About
                            ) {
                                app.settings_section = SettingsSection::General;
                            }
                            let s = app.settings_section;
                            app.load_settings_section_data(s, window, cx);
                            cx.notify();
                        }),
                    ))
                    .child(Self::render_rail_tile(
                        a,
                        "rail-help",
                        "Help",
                        RcIcon::Help,
                        is_help,
                        0,
                        cx.listener(|app, _, window, cx| {
                            app.page = Page::Connection;
                            app.select_settings_section(SettingsSection::Shortcuts, window, cx);
                            cx.notify();
                        }),
                    )),
            )
            .into_any_element()
    }

    fn render_application_workspace(
        &mut self,
        a: &Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rail_view = self.render_primary_rail(a, cx);
        let sidebar_view = if matches!(self.page, Page::Home | Page::Threads | Page::NewSession)
            && self.sidebar_open
        {
            Some(self.render_sessions_sidebar_panel(a, cx))
        } else {
            None
        };
        let sidebar_width = self.sidebar_width;
        let resize_weak = cx.entity().downgrade();

        match self.page {
            Page::Home => {
                let content = self.render_home_dashboard(a, cx);
                let mut frame = self.workspace.frame(a).rail(rail_view);
                if let Some(nav) = sidebar_view {
                    frame = frame.resizable_navigation(
                        "Sessions",
                        "Resize sessions sidebar",
                        sidebar_width,
                        px(210.)..=px(420.),
                        nav,
                        move |next_width, _, cx| {
                            let _ = resize_weak.update(cx, |app, cx| {
                                app.set_sidebar_width(next_width, cx);
                            });
                        },
                    );
                }
                frame.content(content)
            }
            Page::NewSession => {
                let content = self.render_new_session_page(a, cx);
                let mut frame = self.workspace.frame(a).rail(rail_view);
                if let Some(nav) = sidebar_view {
                    frame = frame.resizable_navigation(
                        "Sessions",
                        "Resize sessions sidebar",
                        sidebar_width,
                        px(210.)..=px(420.),
                        nav,
                        move |next_width, _, cx| {
                            let _ = resize_weak.update(cx, |app, cx| {
                                app.set_sidebar_width(next_width, cx);
                            });
                        },
                    );
                }
                frame.content(content)
            }
            Page::Threads => {
                let content = if self.selected_session_id.is_some() {
                    self.render_thread_with_inspector(a, window, cx)
                } else {
                    div()
                        .size_full()
                        .bg(a.palette().sunken.gpui())
                        .p(px(6.))
                        .child(
                            div()
                                .size_full()
                                .rounded(a.panel_radius())
                                .bg(a.palette().canvas.gpui())
                                .border_1()
                                .border_color(a.palette().border.gpui())
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    EmptyState::new(
                                        a,
                                        "workspace-empty-sessions",
                                        "No session open",
                                    )
                                    .description(
                                        "Pick a session from the sidebar, press +, or open a project folder.",
                                    ),
                                ),
                        )
                        .into_any_element()
                };

                let mut frame = self.workspace.frame(a).rail(rail_view);
                if let Some(nav) = sidebar_view {
                    frame = frame.resizable_navigation(
                        "Sessions",
                        "Resize sessions sidebar",
                        sidebar_width,
                        px(210.)..=px(420.),
                        nav,
                        move |next_width, _, cx| {
                            let _ = resize_weak.update(cx, |app, cx| {
                                app.set_sidebar_width(next_width, cx);
                            });
                        },
                    );
                }
                frame.content(content)
            }
            Page::Workers | Page::Harnesses => {
                let content = self.render_agents_hub_page(a, cx);
                self.workspace.frame(a).rail(rail_view).content(content)
            }
            Page::Connection => {
                let content = self.render_full_settings_page(a, cx);
                self.workspace.frame(a).rail(rail_view).content(content)
            }
        }
    }

    fn render_sessions_sidebar_panel(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let filter = self.session_filter_input.read(cx).value().to_string();
        let groups = group_sessions_by_project(&self.sessions, &filter);

        let header = div()
            .px(s.inset_sm())
            .pt(s.inset_sm())
            .pb(px(4.))
            .flex()
            .items_center()
            .gap(px(4.))
            .child(div().flex_1().min_w_0().child(a.field(
                "sidebar-filter-sessions",
                &self.session_filter_input,
                "Filter sessions",
            )))
            .child(icon_button(
                a,
                "sidebar-search-btn",
                RcIcon::Search,
                "Search in conversation (Ctrl+F)",
                self.thread_search_open,
                false,
                cx.listener(|app, _, _, cx| {
                    app.thread_search_open = !app.thread_search_open;
                    cx.notify();
                }),
            ))
            .child(icon_button(
                a,
                "sidebar-new-session",
                RcIcon::Plus,
                "New session draft (Ctrl+N)",
                self.page == Page::NewSession,
                false,
                cx.listener(|app, _, window, cx| {
                    app.open_new_session_draft(window, cx);
                }),
            ));

        let att_active = self.sidebar_mode == SidebarMode::Attention;
        let proj_active = self.sidebar_mode == SidebarMode::ByProject;
        let controls = div()
            .px(s.inset_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                KitButton::new("mode-attention")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .selected(att_active)
                    .toggled(att_active)
                    .h(px(28.))
                    .px(px(4.))
                    .rounded(px(0.))
                    .border_b_2()
                    .border_color(if att_active {
                        p.ink.gpui()
                    } else {
                        transparent_black()
                    })
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sidebar_mode = SidebarMode::Attention;
                        cx.notify();
                    }))
                    .child(
                        Text::new(a, "By attention")
                            .role(TextRole::Caption)
                            .medium(att_active)
                            .muted(!att_active),
                    ),
            )
            .child(
                KitButton::new("mode-project")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .selected(proj_active)
                    .toggled(proj_active)
                    .h(px(28.))
                    .px(px(4.))
                    .rounded(px(0.))
                    .border_b_2()
                    .border_color(if proj_active {
                        p.ink.gpui()
                    } else {
                        transparent_black()
                    })
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.sidebar_mode = SidebarMode::ByProject;
                        cx.notify();
                    }))
                    .child(
                        Text::new(a, "By project")
                            .role(TextRole::Caption)
                            .medium(proj_active)
                            .muted(!proj_active),
                    ),
            );

        let mut list = div()
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(px(4.));

        if self.sessions.is_empty() {
            list = list.child(
                Text::new(a, "No sessions yet")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else if self.sidebar_mode == SidebarMode::ByProject {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(4.))
                    .child(Eyebrow::new(a, "Projects"))
                    .child(icon_button(
                        a,
                        "sidebar-open-folder",
                        RcIcon::FolderAdd,
                        "Open project folder",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.choose_project_folder(window, cx);
                        }),
                    )),
            );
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
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.))
                        .child(
                            KitButton::new(SharedString::from(format!("proj-hdr-{g_idx}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .aria_expanded(!collapsed)
                                .flex_1()
                                .min_w_0()
                                .h(px(28.))
                                .px(px(6.))
                                .rounded(a.radius())
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.toggle_project_collapsed(dir_toggle.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .text_color(p.muted.gpui())
                                                .child(if collapsed {
                                                    RcIcon::ChevronRight.render(px(12.))
                                                } else {
                                                    RcIcon::ChevronDown.render(px(12.))
                                                }),
                                        )
                                        .child(
                                            div()
                                                .size(px(18.))
                                                .rounded(a.radius())
                                                .bg(p.raised.gpui())
                                                .border_1()
                                                .border_color(p.border.gpui())
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    a.text(TextRole::Caption)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(p.muted.gpui())
                                                        .child(group.monogram.clone()),
                                                ),
                                        )
                                        .child(
                                            div().flex_1().min_w_0().overflow_hidden().child(
                                                Text::new(a, truncate_chars(&group.label, 22))
                                                    .role(TextRole::Caption)
                                                    .medium(true),
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            Button::new(a, SharedString::from(format!("proj-add-{g_idx}")), "+")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    cx.stop_propagation();
                                    app.create_session_in(Some(dir_new.clone()), None, window, cx);
                                })),
                        ),
                );

                if !collapsed {
                    let visible_limit = if show_all { group.sessions.len() } else { 5 };
                    for session in group.sessions.iter().take(visible_limit) {
                        let sid = session.id.clone();
                        let active = self.selected_session_id.as_deref() == Some(sid.as_str());
                        let is_running = self.active_sessions.contains(&sid);
                        let needs_attention = self.attention_sessions.contains(&sid);
                        let title = truncate_chars(&session_display_title(session), 24);
                        let age = format_relative_age(
                            session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                        );

                        list = list.child(
                            KitButton::new(SharedString::from(format!("ses-row-{sid}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .selected(active)
                                .w_full()
                                .h(px(28.))
                                .pl(px(22.))
                                .pr(px(8.))
                                .rounded(a.radius())
                                .when(active, |btn| btn.bg(p.selected.gpui()))
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.select_session(sid.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .when(needs_attention || is_running, |r| {
                                                    r.child(div().size(px(6.)).rounded_full().bg(
                                                        if needs_attention {
                                                            p.primary.gpui()
                                                        } else {
                                                            p.success.gpui()
                                                        },
                                                    ))
                                                })
                                                .child(
                                                    div().flex_1().min_w_0().overflow_hidden().child(
                                                        Text::new(a, title)
                                                            .role(TextRole::Caption)
                                                            .medium(active || needs_attention)
                                                            .muted(!active && !needs_attention && !is_running),
                                                    ),
                                                ),
                                        )
                                        .when(!age.is_empty(), |row| {
                                            row.child(
                                                Text::new(a, age)
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                        }),
                                ),
                        );
                    }
                    if group.sessions.len() > 5 {
                        let extra = group.sessions.len() - 5;
                        list = list.child(
                            div().pl(px(18.)).child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("proj-more-{g_idx}")),
                                    if show_all {
                                        "Show less".into()
                                    } else {
                                        format!("Show more {extra}")
                                    },
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.toggle_project_show_all(dir_more.clone(), cx);
                                })),
                            ),
                        );
                    }
                }
            }

            if !rest.is_empty() {
                list = list.child(div().pt(s.gap_sm()).child(Eyebrow::new(a, "Recents")));
                for group in rest.iter().take(12) {
                    for session in &group.sessions {
                        let sid = session.id.clone();
                        let active = self.selected_session_id.as_deref() == Some(sid.as_str());
                        let title = truncate_chars(&session_display_title(session), 23);
                        let sub = truncate_chars(&group.label, 25);
                        let age = format_relative_age(
                            session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                        );

                        list = list.child(
                            KitButton::new(SharedString::from(format!("rec-{sid}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .selected(active)
                                .w_full()
                                .h(px(46.))
                                .px(px(6.))
                                .py(px(4.))
                                .rounded(a.radius())
                                .when(active, |btn| btn.bg(p.selected.gpui()))
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.select_session(sid.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
                                        .flex()
                                        .items_start()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .mt(px(2.))
                                                .size(px(18.))
                                                .flex_none()
                                                .rounded(a.radius())
                                                .bg(p.raised.gpui())
                                                .border_1()
                                                .border_color(p.border.gpui())
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    a.text(TextRole::Caption)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(p.muted.gpui())
                                                        .child(monogram(&group.label)),
                                                ),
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
                                                                .child(
                                                                    Text::new(a, title)
                                                                        .role(TextRole::Caption)
                                                                        .medium(active)
                                                                        .muted(!active),
                                                                ),
                                                        )
                                                        .when(!age.is_empty(), |r| {
                                                            r.child(
                                                                Text::new(a, age)
                                                                    .role(TextRole::Caption)
                                                                    .muted(true),
                                                            )
                                                        }),
                                                )
                                                .child(
                                                    Text::new(a, sub)
                                                        .role(TextRole::Caption)
                                                        .muted(true),
                                                ),
                                        ),
                                ),
                        );
                    }
                }
            }
        } else {
            let needle = filter.trim().to_lowercase();
            let mut prioritized: Vec<&redcode_client::SessionInfo> = self
                .sessions
                .iter()
                .filter(|session| {
                    if needle.is_empty() {
                        return true;
                    }
                    let title_full = session_display_title(session);
                    title_full.to_lowercase().contains(&needle)
                        || session.location.directory.to_lowercase().contains(&needle)
                })
                .collect();
            prioritized.sort_by_key(|s| {
                if self.attention_sessions.contains(&s.id) {
                    0u8
                } else if self.active_sessions.contains(&s.id) {
                    1u8
                } else {
                    2u8
                }
            });

            for session in prioritized {
                let title_full = session_display_title(session);
                let sid = session.id.clone();
                let sid_click = sid.clone();
                let active = self.selected_session_id.as_deref() == Some(sid.as_str());
                let is_running = self.active_sessions.contains(&sid);
                let needs_attention = self.attention_sessions.contains(&sid);
                let dir_name = directory_basename(&session.location.directory);
                let age = format_relative_age(
                    session.time.as_ref().and_then(|t| t.updated.or(t.created)),
                );

                list = list.child(
                    KitButton::new(SharedString::from(format!("att-{sid}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .selected(active)
                        .w_full()
                        .h(px(48.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(a.radius())
                        .when(active, |btn| btn.bg(p.selected.gpui()))
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_session(sid_click.clone(), window, cx);
                        }))
                        .child(
                            div()
                                .w_full()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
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
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .when(needs_attention || is_running, |r| {
                                                    r.child(div().size(px(6.)).rounded_full().bg(
                                                        if needs_attention {
                                                            p.primary.gpui()
                                                        } else {
                                                            p.success.gpui()
                                                        },
                                                    ))
                                                })
                                                .child(
                                                    Text::new(a, truncate_chars(&title_full, 24))
                                                        .role(TextRole::Caption)
                                                        .medium(active || needs_attention)
                                                        .muted(
                                                            !active
                                                                && !needs_attention
                                                                && !is_running,
                                                        ),
                                                ),
                                        )
                                        .when(!age.is_empty(), |r| {
                                            r.child(
                                                Text::new(a, age)
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(4.))
                                        .child(
                                            Text::new(a, truncate_chars(&dir_name, 22))
                                                .role(TextRole::Caption)
                                                .muted(true),
                                        )
                                        .when(needs_attention, |r| {
                                            r.child(
                                                Badge::new(
                                                    a,
                                                    SharedString::from(format!("att-badge-{sid}")),
                                                    "Needs input",
                                                )
                                                .tone(Tone::Warning),
                                            )
                                        })
                                        .when(!needs_attention && is_running, |r| {
                                            r.child(
                                                Badge::new(
                                                    a,
                                                    SharedString::from(format!("run-badge-{sid}")),
                                                    "Running",
                                                )
                                                .tone(Tone::Success),
                                            )
                                        }),
                                ),
                        ),
                );
            }
        }

        SidebarPanel::new("sessions-sidebar-panel", "Sessions", list)
            .header(header)
            .controls(controls)
            .render(a)
    }

    fn render_thread_with_inspector(
        &self,
        a: &Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let thread = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(a.panel_radius())
            .bg(p.canvas.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .overflow_hidden()
            .child(self.render_thread_pane(a, window, cx))
            .into_any_element();

        if !self.inspector_open {
            return div()
                .size_full()
                .min_w_0()
                .min_h_0()
                .bg(p.sunken.gpui())
                .p(px(6.))
                .child(thread)
                .into_any_element();
        }
        let inspector = div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(a.panel_radius())
            .bg(p.canvas.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .overflow_hidden()
            .child(self.render_workbench_pane(a, cx))
            .into_any_element();

        let viewport_w = window.viewport_size().width;
        let reserved = px(58.) + if self.sidebar_open { self.sidebar_width } else { px(0.) };
        let available = (viewport_w - reserved).max(px(640.));
        let min_thread = px(380.);
        let max_thread = (available - px(280.)).max(min_thread);
        let thread_extent = (available - self.inspector_width).clamp(min_thread, max_thread);
        let avail_for_cb = available;
        let weak = cx.entity().downgrade();

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.sunken.gpui())
            .p(px(6.))
            .child(
                SplitView::new(
                    "thread-inspector-split",
                    "Resize workbench panel",
                    Axis::Horizontal,
                    thread_extent,
                    min_thread..=max_thread,
                    self.inspector_divider.clone(),
                )
                .render(thread, inspector, move |new_thread_w, _, cx| {
                    let new_insp = (avail_for_cb - new_thread_w).clamp(px(280.), px(760.));
                    let _ = weak.update(cx, |app, cx| {
                        app.set_inspector_width(new_insp, cx);
                    });
                }),
            )
            .into_any_element()
    }

    fn render_thread_pane(
        &self,
        a: &Appearance,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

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
                        "Pick a session from the sidebar or press + New.",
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
        let active_variant = session.model.as_ref().and_then(|m| m.variant.clone());
        let context_pct = compute_context_percent(session, &self.models);
        let cost_label = session
            .cost
            .filter(|v| *v > 0.0001)
            .map(|v| format!("${v:.2}"));
        let _project_name = directory_basename(&session.location.directory);
        let diff_count = self.active_session.diffs.len();
        let is_running =
            self.active_sessions.contains(&session.id) || self.active_session.sending;
        let running_elapsed = if is_running {
            let started_ms = self
                .active_session
                .messages
                .iter()
                .rev()
                .find_map(|m| match m {
                    SessionMessage::Assistant { time: Some(t), .. } if t.completed.is_none() => {
                        t.created
                    }
                    _ => None,
                })
                .or_else(|| session.time.as_ref().and_then(|t| t.updated));
            started_ms.and_then(|start| {
                let start_ms = if start < 10_000_000_000 {
                    start.saturating_mul(1000)
                } else {
                    start
                };
                let now_ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .ok()?
                    .as_millis() as u64;
                let diff = now_ms.saturating_sub(start_ms);
                (diff > 0 && diff < 86_400_000).then(|| format_elapsed_ms(diff as i64))
            })
        } else {
            None
        };
        let has_pending_requests =
            !self.active_session.permissions.is_empty() || !self.active_session.forms.is_empty();
        let is_renaming = self.renaming_session_id.as_deref() == Some(session.id.as_str());

        let menu_weak = cx.entity().downgrade();
        let sid_rename = session.id.clone();
        let sid_archive = session.id.clone();
        let sid_delete = session.id.clone();
        let notices_label = if self.show_system_notices {
            "Hide Internal Notices"
        } else {
            "Show Internal Notices"
        };
        let visible_tab_pos = {
            let visible: Vec<&String> = self
                .open_tabs
                .iter()
                .filter(|id| self.sessions.iter().any(|s| &s.id == *id))
                .collect();
            if visible.len() > 1 {
                visible
                    .iter()
                    .position(|id| id.as_str() == session.id.as_str())
                    .map(|pos| (pos, visible.len()))
            } else {
                None
            }
        };
        let mut session_actions = vec![
            GhostMenuItem::new("Rename Session…", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.begin_rename_session(sid_rename.clone(), w, cx);
                    });
                }
            }),
            GhostMenuItem::new("Fork Session", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.fork_active_session(w, cx);
                    });
                }
            }),
            GhostMenuItem::new("Copy Session ID", {
                let weak = menu_weak.clone();
                move |_, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.copy_active_session_id(cx);
                    });
                }
            }),
            GhostMenuItem::new(notices_label, {
                let weak = menu_weak.clone();
                move |_, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.toggle_system_notices(cx);
                    });
                }
            }),
            GhostMenuItem::new("Archive Session", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.archive_session(sid_archive.clone(), w, cx);
                    });
                }
            }),
            GhostMenuItem::new("Delete Session", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.delete_session(sid_delete.clone(), w, cx);
                    });
                }
            }),
        ];
        if let Some((pos, len)) = visible_tab_pos {
            let sid_move_left = session.id.clone();
            let sid_move_right = session.id.clone();
            let mut move_left = GhostMenuItem::new("Move Tab Left", {
                let weak = menu_weak.clone();
                move |_, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.move_open_tab(sid_move_left.clone(), -1, cx);
                    });
                }
            });
            move_left.disabled = pos == 0;
            let mut move_right = GhostMenuItem::new("Move Tab Right", {
                let weak = menu_weak.clone();
                move |_, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.move_open_tab(sid_move_right.clone(), 1, cx);
                    });
                }
            });
            move_right.disabled = pos + 1 >= len;
            session_actions.push(move_left);
            session_actions.push(move_right);
        }

        let search_needle = if self.thread_search_open {
            self.thread_search_input
                .read(cx)
                .value()
                .trim()
                .to_lowercase()
        } else {
            String::new()
        };
        let projected = project_timeline(&self.active_session.messages, self.show_system_notices);
        let filtered_entries: Vec<TimelineEntry> = if search_needle.is_empty() {
            projected.entries
        } else {
            projected
                .entries
                .into_iter()
                .filter(|entry| timeline_entry_matches(entry, &search_needle))
                .collect()
        };
        let total_matches = if search_needle.is_empty() {
            0
        } else {
            filtered_entries.len()
        };
        let current_match_idx = if total_matches == 0 {
            0
        } else {
            self.thread_search_match_index % total_matches
        };

        let delivery_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Delivery;
        let creator_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Creator;
        let term_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Terminal;
        let review_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Review;
        let browser_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::Browser;
        let file_active = self.inspector_open
            && !self.workbench_launcher_open
            && self.inspector_tab == InspectorTab::File;

        let header = div()
            .flex_none()
            .px(s.inset_sm())
            .py(px(6.))
            .border_b_1()
            .border_color(p.border.gpui())
            .bg(p.canvas.gpui())
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(icon_button(
                                a,
                                "hdr-project-btn",
                                RcIcon::Monitor,
                                format!("Open folder: {}", session.location.directory),
                                false,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.open_active_directory_in_os(cx);
                                }),
                            ))
                            .child(self.render_session_ancestor_trail(session, a, cx))
                            .child({
                                let sid_inline_ren = session.id.clone();
                                KitButton::new("hdr-session-title-rename")
                                    .ghost()
                                    .compact()
                                    .with_size(Size::XSmall)
                                    .h(px(24.))
                                    .px(px(6.))
                                    .min_w_0()
                                    .rounded(a.radius())
                                    .tooltip("Rename session")
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.begin_rename_session(
                                            sid_inline_ren.clone(),
                                            window,
                                            cx,
                                        );
                                    }))
                                    .child(
                                        Text::new(
                                            a,
                                            truncate_chars(&session_display_title(session), 26),
                                        )
                                        .role(TextRole::Caption)
                                        .medium(true),
                                    )
                            })
                            .child(self.render_session_running_menu(session, a, cx))
                            .when_some(context_pct, |row, pct| {
                                let pct_color = if pct >= 85 {
                                    p.danger.gpui()
                                } else if pct >= 65 {
                                    p.primary.gpui()
                                } else {
                                    p.muted.gpui()
                                };
                                row.child(
                                    KitButton::new("session-ctx-pct")
                                        .ghost()
                                        .compact()
                                        .with_size(Size::XSmall)
                                        .h(px(24.))
                                        .px(px(6.))
                                        .rounded(a.radius())
                                        .text_color(pct_color)
                                        .tooltip("Inspect context window usage")
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.open_inspector_ext(
                                                InspectorTab::Context,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(11.))
                                                .text_color(pct_color)
                                                .child(format!("{pct}%")),
                                        ),
                                )
                            })
                            .when_some(cost_label, |row, cost| {
                                row.child(Text::new(a, format!("· {cost}")).role(TextRole::Caption).muted(true))
                            })
                            .when(is_running, |row| {
                                let label = match &running_elapsed {
                                    Some(dur) => format!("Running · {dur}"),
                                    None => "Running".to_owned(),
                                };
                                row.child(StatusIndicator::new(a, label).tone(Tone::Success))
                            })
                            .when(!is_running && has_pending_requests, |row| {
                                row.child(
                                    StatusIndicator::new(a, "Waiting approval").tone(Tone::Warning),
                                )
                            })
                            .when(!is_running && !has_pending_requests, |row| {
                                row.child(
                                    KitButton::new("hdr-install-plugin")
                                        .outline()
                                        .compact()
                                        .with_size(Size::XSmall)
                                        .h(px(24.))
                                        .px(px(8.))
                                        .rounded(a.radius())
                                        .bg(p.raised.gpui())
                                        .border_color(p.border.gpui())
                                        .text_color(p.ink.gpui())
                                        .tooltip("Browse and install Creator plugins")
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.creator_subtab = 1;
                                            app.open_inspector_ext(
                                                InspectorTab::Creator,
                                                window,
                                                cx,
                                            );
                                        }))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(5.))
                                                .child(RcIcon::Extensions.render(px(12.)))
                                                .child(
                                                    Text::new(a, "Install plugin")
                                                        .role(TextRole::Caption)
                                                        .medium(true),
                                                ),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(icon_button(
                                a,
                                "tb-fork",
                                RcIcon::BranchOut,
                                "Fork session",
                                false,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.fork_active_session(window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-copy-id",
                                RcIcon::Copy,
                                "Copy session ID",
                                false,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.copy_active_session_id(cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-search",
                                RcIcon::Search,
                                "Search in conversation (Ctrl+F)",
                                self.thread_search_open,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.thread_search_open = !app.thread_search_open;
                                    if !app.thread_search_open {
                                        app.thread_search_match_index = 0;
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-delivery",
                                RcIcon::Activity,
                                "Toggle delivery & mission control",
                                delivery_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Delivery, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-creator",
                                RcIcon::GridPlus,
                                "Toggle Creator components & plugins",
                                creator_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Creator, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-term",
                                if term_active {
                                    RcIcon::TerminalActive
                                } else {
                                    RcIcon::Terminal
                                },
                                "Toggle terminal",
                                term_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Terminal, window, cx);
                                }),
                            ))
                            .child(icon_button_with_count(
                                a,
                                "tb-review",
                                if review_active {
                                    RcIcon::ReviewActive
                                } else {
                                    RcIcon::Review
                                },
                                "Toggle review & changes",
                                diff_count,
                                review_active,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Review, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-browser",
                                RcIcon::Globe,
                                "Toggle browser panel",
                                browser_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::Browser, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "tb-files",
                                if file_active {
                                    RcIcon::FileTreeActive
                                } else {
                                    RcIcon::FileTree
                                },
                                "Toggle file tree",
                                file_active,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.toggle_inspector_ext(InspectorTab::File, window, cx);
                                }),
                            ))
                            .child(div().mx(px(3.)).w(px(1.)).h(px(16.)).bg(p.border.gpui()))
                            .child(icon_button(
                                a,
                                "tb-sidebar-right",
                                RcIcon::SidebarRight,
                                "Toggle workbench panel",
                                self.inspector_open,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.toggle_inspector(cx);
                                }),
                            ))
                            .when(is_running, |row| {
                                row.child(
                                    KitButton::new("tb-stop")
                                        .ghost()
                                        .compact()
                                        .with_size(Size::Small)
                                        .size(px(28.))
                                        .p_0()
                                        .rounded(a.radius())
                                        .text_color(p.danger.gpui())
                                        .accessibility_label("Stop generation")
                                        .tooltip("Stop generation (Esc)")
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.interrupt_active_session(window, cx);
                                        }))
                                        .child(RcIcon::Stop.render(px(14.))),
                                )
                            })
                            .child(ghost_icon_dropdown(
                                a,
                                "session-actions-menu",
                                RcIcon::MoreHorizontal,
                                "Session actions",
                                Anchor::TopRight,
                                session_actions,
                            )),
                    ),
            )
            .when(is_renaming, |hdr| {
                hdr.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            "rename-session-input",
                            &self.rename_input,
                            "Session title",
                        )))
                        .child(
                            Button::new(a, "btn-rename-save", "Save")
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.commit_rename_session(window, cx);
                                })),
                        )
                        .child(
                            Button::new(a, "btn-rename-cancel", "Cancel")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.cancel_rename_session(cx);
                                })),
                        ),
                )
            })
            .when(self.thread_search_open, |hdr| {
                let has_needle = !search_needle.is_empty();
                hdr.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            "thread-search-input",
                            &self.thread_search_input,
                            "Search in conversation",
                        )))
                        .when(has_needle, |bar| {
                            let badge = if total_matches > 0 {
                                Badge::new(
                                    a,
                                    "thread-search-count",
                                    format!("{} / {}", current_match_idx + 1, total_matches),
                                )
                                .tone(Tone::Info)
                            } else {
                                Badge::new(a, "thread-search-count", "0 matches")
                                    .tone(Tone::Warning)
                            };
                            bar.child(badge)
                                .child(icon_button(
                                    a,
                                    "btn-thread-search-prev",
                                    RcIcon::ArrowLeft,
                                    "Previous match",
                                    false,
                                    total_matches == 0,
                                    cx.listener(move |app, _, _, cx| {
                                        app.step_thread_search(-1, total_matches, cx);
                                    }),
                                ))
                                .child(icon_button(
                                    a,
                                    "btn-thread-search-next",
                                    RcIcon::ArrowRight,
                                    "Next match",
                                    false,
                                    total_matches == 0,
                                    cx.listener(move |app, _, _, cx| {
                                        app.step_thread_search(1, total_matches, cx);
                                    }),
                                ))
                        })
                        .child(
                            Button::new(a, "btn-close-thread-search", "Close")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.thread_search_open = false;
                                    app.thread_search_match_index = 0;
                                    cx.notify();
                                })),
                        ),
                )
            });

        let mut column = div()
            .w_full()
            .max_w(px(740.))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(self.render_outputs_summary_card(a, cx))
            .child(self.render_subagent_timeline_strip(a, cx));

        if projected.hidden_system_count > 0 {
            column = column.child(
                div().flex().items_center().justify_end().child(
                    Button::new(
                        a,
                        "btn-show-hidden-notices",
                        format!(
                            "{} internal notice{} hidden · Show",
                            projected.hidden_system_count,
                            if projected.hidden_system_count == 1 {
                                ""
                            } else {
                                "s"
                            }
                        ),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.toggle_system_notices(cx);
                    })),
                ),
            );
        }

        if self.active_session.loading && filtered_entries.is_empty() {
            column = column.child(
                Text::new(a, "Loading conversation…")
                    .role(TextRole::Body)
                    .muted(true),
            );
        } else if filtered_entries.is_empty() {
            if search_needle.is_empty() {
                column = column.child(
                    EmptyState::new(a, "empty-thread", session_display_title(session))
                        .description("Ask anything below with Ctrl+Enter (Shift+Enter for new line)."),
                );
            } else {
                column = column.child(
                    EmptyState::new(a, "empty-thread-search", "No matching messages")
                        .description("Try a different search query or close search to view the full thread."),
                );
            }
        } else {
            for (entry_idx, entry) in filtered_entries.into_iter().enumerate() {
                let is_active_match = !search_needle.is_empty() && entry_idx == current_match_idx;
                match entry {
                    TimelineEntry::User { id, text } => {
                        let sid_rev = session.id.clone();
                        let mid_rev = id.clone();
                        let txt_rev = text.clone();
                        let txt_copy = text.clone();
                        column = column.child(
                            div()
                                .w_full()
                                .py(px(4.))
                                .when(is_active_match, |row| {
                                    row.border_l_2()
                                        .border_color(p.primary.gpui())
                                        .pl(px(8.))
                                })
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_start()
                                        .gap(s.gap_sm())
                                        .child(Text::new(a, "›").role(TextRole::Body).muted(true))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Text::new(a, text).role(TextRole::Body)),
                                        ),
                                )
                                .child(
                                    div()
                                        .pl(px(16.))
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .when(session.parent_id.is_none(), |row| {
                                            row.child(icon_button(
                                                a,
                                                SharedString::from(format!("usr-rev-{id}")),
                                                RcIcon::Undo,
                                                "Revert / Edit from here",
                                                false,
                                                false,
                                                cx.listener(move |app, _, window, cx| {
                                                    app.revert_to_message(
                                                        sid_rev.clone(),
                                                        mid_rev.clone(),
                                                        txt_rev.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }),
                                            ))
                                        })
                                        .child(icon_button(
                                            a,
                                            SharedString::from(format!("usr-fork-{id}")),
                                            RcIcon::BranchOut,
                                            "Fork session from here",
                                            false,
                                            false,
                                            cx.listener(|app, _, window, cx| {
                                                app.fork_active_session(window, cx);
                                            }),
                                        ))
                                        .child(icon_button(
                                            a,
                                            SharedString::from(format!("usr-copy-{id}")),
                                            RcIcon::Copy,
                                            "Copy prompt",
                                            false,
                                            false,
                                            cx.listener(move |app, _, _, cx| {
                                                app.copy_text(txt_copy.clone(), "Prompt", cx);
                                            }),
                                        )),
                                ),
                        );
                    }
                    TimelineEntry::WorkSummary {
                        id,
                        summary,
                        failed_count,
                        steps,
                    } => {
                        let search_matched_work = !search_needle.is_empty()
                            && work_summary_matches(&summary, &steps, &search_needle);
                        let expanded = self.expanded_work.contains(&id) || search_matched_work;
                        let toggle_id = id.clone();
                        let mut work_col = div()
                            .w_full()
                            .when(is_active_match, |row| {
                                row.border_l_2()
                                    .border_color(p.primary.gpui())
                                    .pl(px(8.))
                            })
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                            div().flex().items_center().child(
                                KitButton::new(SharedString::from(format!("work-{id}")))
                                    .ghost()
                                    .compact()
                                    .with_size(Size::XSmall)
                                    .h(px(24.))
                                    .px(px(4.))
                                    .rounded(a.radius())
                                    .aria_expanded(expanded)
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.toggle_work_expanded(toggle_id.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Text::new(a, summary)
                                                    .role(TextRole::Caption)
                                                    .medium(true)
                                                    .muted(failed_count == 0),
                                            )
                                            .child(
                                                Text::new(a, if expanded { "⌃" } else { "⌄" })
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            ),
                                    ),
                            ),
                        );

                        if expanded {
                            let mut step_list = div()
                                .w_full()
                                .pl(s.inset_sm())
                                .border_l_1()
                                .border_color(p.border.gpui())
                                .flex()
                                .flex_col()
                                .gap(px(2.));
                            for (s_idx, step) in steps.iter().enumerate() {
                                step_list = step_list.child(render_specialized_tool_step(
                                    self, a, s_idx, step, cx,
                                ));
                            }
                            work_col = work_col.child(step_list);
                        }
                        column = column.child(work_col);
                    }
                    TimelineEntry::AssistantReply { id, text, footer } => {
                        let copy_reply = text.clone();
                        column = column.child(
                            div()
                                .w_full()
                                .when(is_active_match, |row| {
                                    row.border_l_2()
                                        .border_color(p.primary.gpui())
                                        .pl(px(8.))
                                })
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(render_markdown_body(a, &id, &text))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(icon_button(
                                            a,
                                            SharedString::from(format!("ast-copy-{id}")),
                                            RcIcon::Copy,
                                            "Copy response",
                                            false,
                                            false,
                                            cx.listener(move |app, _, _, cx| {
                                                app.copy_text(
                                                    copy_reply.clone(),
                                                    "Assistant response",
                                                    cx,
                                                );
                                            }),
                                        ))
                                        .child(
                                            Text::new(a, footer)
                                                .role(TextRole::Caption)
                                                .muted(true),
                                        ),
                                ),
                        );
                    }
                    TimelineEntry::SystemNote { text } => {
                        column = column.child(
                            div()
                                .w_full()
                                .when(is_active_match, |row| {
                                    row.border_l_2()
                                        .border_color(p.primary.gpui())
                                        .pl(px(8.))
                                })
                                .child(Text::new(a, text).role(TextRole::Caption).muted(true)),
                        );
                    }
                }
            }
        }

        if !self.active_session.diffs.is_empty() && !is_running {
            column = column.child(self.render_turn_changes_card(a, cx));
        }

        let scroll_area = div()
            .id("thread-editorial-scroll")
            .track_scroll(&self.timeline_scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(s.inset_lg())
            .py(s.inset_md())
            .child(column);

        let scrolled_up = self.is_timeline_scrolled_up();

        // Build borderless ghost dropdown items for the 5 Primary Writing Modes (+ review & custom), Models, Variants.
        let agent_weak = cx.entity().downgrade();
        let agent_choices = primary_writing_modes(&self.agents);
        let agent_menu_actions: Vec<GhostMenuItem> = agent_choices
            .into_iter()
            .map(|(id, name)| {
                let weak = agent_weak.clone();
                let desc = agent_mode_description(&id);
                let label = if id == agent {
                    format!("✓ {name} — {desc}")
                } else {
                    format!("{name} — {desc}")
                };
                GhostMenuItem::new(label, move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.switch_agent(id.clone(), w, cx);
                    });
                })
            })
            .collect();

        let model_weak = cx.entity().downgrade();
        let mut enabled_models: Vec<&redcode_client::ModelInfo> = self
            .models
            .iter()
            .filter(|m| m.enabled)
            .collect();
        // Sort Favorites first, then Recents, then catalog order (matching providers/models/sections.ts).
        enabled_models.sort_by_key(|m| {
            if self.favorite_models.contains(&m.id) {
                0usize
            } else if let Some(pos) = self.recent_models.iter().position(|r| r == &m.id) {
                1 + pos
            } else {
                100
            }
        });
        enabled_models.truncate(32);
        let mut model_menu_actions: Vec<GhostMenuItem> = enabled_models
            .iter()
            .map(|m| {
                let weak = model_weak.clone();
                let pid = m.provider_id.clone();
                let mid = m.id.clone();
                let is_current = session.model.as_ref().is_some_and(|cur| {
                    cur.model_id.as_deref() == Some(m.id.as_str())
                        && (cur.provider_id.is_none()
                            || cur.provider_id.as_deref() == Some(m.provider_id.as_str()))
                });
                let star = if self.favorite_models.contains(&m.id) {
                    "★ "
                } else {
                    ""
                };
                let check = if is_current { "✓ " } else { "" };
                let display = format!("{check}{star}{} · {}", m.name, m.provider_id);
                GhostMenuItem::new(display, move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.switch_model(ModelRef::new(pid.clone(), mid.clone(), None), w, cx);
                    });
                })
            })
            .collect();
        if let Some(cur_mid) = session.model.as_ref().and_then(|m| m.model_id.clone()) {
            let is_fav = self.favorite_models.contains(&cur_mid);
            let w_fav = model_weak.clone();
            model_menu_actions.push(GhostMenuItem::new(
                if is_fav {
                    "☆ Remove current model from Favorites"
                } else {
                    "★ Pin current model to Favorites"
                },
                move |_, cx| {
                    let _ = w_fav.update(cx, |app, cx| {
                        app.toggle_favorite_model(cur_mid.clone(), cx);
                    });
                },
            ));
        }
        model_menu_actions.push(GhostMenuItem::new("Manage models & S1/S2…", {
            let w_m = model_weak.clone();
            move |w, cx| {
                let _ = w_m.update(cx, |app, cx| {
                    app.page = Page::Connection;
                    app.select_settings_section(SettingsSection::Models, w, cx);
                    cx.notify();
                });
            }
        }));

        let current_model_variants: Vec<String> = session
            .model
            .as_ref()
            .and_then(|mref| {
                let mid = mref.model_id.as_deref()?;
                self.models
                    .iter()
                    .find(|m| m.id == mid || m.model_id.as_deref() == Some(mid))
                    .map(|m| m.variant_ids())
            })
            .unwrap_or_default();

        let variant_weak = cx.entity().downgrade();
        let variant_menu_actions: Vec<GhostMenuItem> = if current_model_variants.is_empty() {
            Vec::new()
        } else {
            let mut items = vec![GhostMenuItem::new(
                if active_variant.is_none() {
                    "✓ Default effort"
                } else {
                    "Default effort"
                },
                {
                    let weak = variant_weak.clone();
                    move |w, cx| {
                        let _ = weak.update(cx, |app, cx| {
                            app.switch_reasoning_variant(None, w, cx);
                        });
                    }
                },
            )];
            for v in current_model_variants {
                let weak = variant_weak.clone();
                let is_cur = active_variant.as_deref() == Some(v.as_str());
                let label = if is_cur { format!("✓ {v}") } else { v.clone() };
                items.push(GhostMenuItem::new(label, move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.switch_reasoning_variant(Some(v.clone()), w, cx);
                    });
                }));
            }
            items
        };

        let draft_now = self.composer_input.read(cx).value().to_string();
        let active_popup = detect_composer_popup(&draft_now, self.composer_mode);
        let is_shell_mode = self.composer_mode == ComposerMode::Shell;
        let draft_mentions = if is_shell_mode {
            Vec::new()
        } else {
            extract_draft_mentions(&draft_now)
        };
        let is_stopping = is_running
            && draft_now.trim().is_empty()
            && self.composer_comments.is_empty()
            && !is_shell_mode;
        let composer_focused = self.composer_input.focus_handle(cx).is_focused(window);
        let mode_color = a.series_color(agent_series_role(&agent)).gpui();
        // Merge effort variants cleanly into the top of the unified Model+Effort menu
        // so the composer stays ultra-compact (`✦ Model High ⌄`) with zero extra clutter.
        let mut unified_model_menu: Vec<GhostMenuItem> = Vec::new();
        if !variant_menu_actions.is_empty() {
            for item in variant_menu_actions {
                let lbl = format!("Effort · {}", item.label);
                unified_model_menu.push(GhostMenuItem {
                    label: lbl.into(),
                    disabled: item.disabled,
                    invoke: item.invoke,
                });
            }
        }
        unified_model_menu.extend(model_menu_actions);

        let composer_border = if is_shell_mode {
            p.primary.gpui()
        } else if composer_focused {
            a.workspace_colors().focus.gpui()
        } else {
            a.workspace_colors().edge.gpui().blend(mode_color.opacity(0.35))
        };
        let parent_sid = session.parent_id.clone();

        // Unified `+` Add Menu matching `ComposerEditorAddMenu` (`Images & files`, `/`, `@`, `!`, `/goal`)
        let add_weak = cx.entity().downgrade();
        let add_menu_actions = vec![
            GhostMenuItem::new("Images & files… (Ctrl+U)", {
                let w = add_weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.pick_composer_attachments(window, cx);
                    });
                }
            }),
            GhostMenuItem::new("Commands (/)", {
                let w = add_weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.composer_mode = ComposerMode::Normal;
                        app.composer_input
                            .update(cx, |f, cx| f.set_value("/", window, cx));
                        app.composer_input
                            .update(cx, |f, cx| f.focus(window, cx));
                        cx.notify();
                    });
                }
            }),
            GhostMenuItem::new("Context (@)", {
                let w = add_weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.composer_mode = ComposerMode::Normal;
                        let cur = app.composer_input.read(cx).value().to_string();
                        let next = if cur.is_empty() || cur.ends_with(char::is_whitespace) {
                            format!("{cur}@")
                        } else {
                            format!("{cur} @")
                        };
                        app.composer_input
                            .update(cx, |f, cx| f.set_value(next, window, cx));
                        app.composer_input
                            .update(cx, |f, cx| f.focus(window, cx));
                        cx.notify();
                    });
                }
            }),
            GhostMenuItem::new("Shell command (!) (Ctrl+Shift+X)", {
                let w = add_weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.enter_shell_mode(window, cx);
                    });
                }
            }),
            GhostMenuItem::new("Autonomous /goal runner", {
                let w = add_weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.goal_dialog_open = !app.goal_dialog_open;
                        if app.goal_dialog_open
                            && let Some(sid) = app.selected_session_id.clone()
                        {
                            app.reload_session_goal(sid, window, cx);
                        }
                        cx.notify();
                    });
                }
            }),
        ];

        let dock_and_composer = div()
            .flex_none()
            .w_full()
            .px(s.inset_lg())
            .pb(s.inset_md())
            .pt(px(6.))
            .child(
                div()
                    .w_full()
                    .max_w(px(740.))
                    .mx_auto()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .when(scrolled_up, |col| {
                        col.child(
                            div().flex().justify_center().child(
                                Button::new(a, "btn-jump-latest", "↓ Jump to latest")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.scroll_timeline_to_bottom(cx);
                                    })),
                            ),
                        )
                    })
                    .child(self.render_live_turn_status(a, cx))
                    .child(self.render_task_activity_strip(a, cx))
                    .child(self.render_inbox_queue_strip(a, cx))
                    .when(self.intelligence_dialog_open, |col| {
                        col.child(self.render_intelligence_dialog(a, cx))
                    })
                    .when(self.goal_dialog_open, |col| {
                        col.child(self.render_goal_dialog(a, cx))
                    })
                    .child(self.render_full_interaction_dock(a, cx))
                    .when_some(active_popup, |col, popup| {
                        col.child(self.render_composer_popup(a, popup, cx))
                    })
                    .when_some(parent_sid, |col, pid| {
                        col.child(
                            Card::new(a).child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(s.gap_sm())
                                    .child(
                                        Text::new(
                                            a,
                                            "Viewing child subagent session. Prompts are owned by the parent session.",
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    )
                                    .child(
                                        Button::new(a, "btn-back-to-parent", "Back to parent")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.select_session(pid.clone(), window, cx);
                                            })),
                                    ),
                            ),
                        )
                    })
                    .child(
                        div()
                            .w_full()
                            .rounded(px(18.))
                            .bg(p.sunken.gpui())
                            .border_1()
                            .border_color(composer_border)
                            .px(px(14.))
                            .pt(px(11.))
                            .pb(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            // Attachments, Inline @Mentions & Comment Chips strip (normal mode only)
                            .when(
                                !is_shell_mode
                                    && (!self.composer_comments.is_empty()
                                        || !self.composer_attachments.is_empty()
                                        || !draft_mentions.is_empty()),
                                |box_div| {
                                    let mut chips = div().flex().flex_wrap().gap(px(4.));
                                    for (idx, tok) in draft_mentions.iter().enumerate() {
                                        let tok_rm = tok.clone();
                                        chips = chips.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("mention-chip-{idx}")),
                                                format!("@{} ×", truncate_chars(tok, 36)),
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.remove_draft_mention(
                                                    tok_rm.clone(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        );
                                    }
                                    for (idx, chip) in self.composer_comments.iter().enumerate() {
                                        let cid = chip.id.clone();
                                        chips = chips.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("cmt-chip-{idx}")),
                                                format!("💬 {} ×", truncate_chars(&chip.label, 28)),
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.remove_composer_comment(&cid, cx);
                                            })),
                                        );
                                    }
                                    for (idx, att) in self.composer_attachments.iter().enumerate() {
                                        let p_rm = att.path.clone();
                                        chips = chips.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("att-rm-{idx}")),
                                                format!("📎 {} ×", att.name),
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.remove_composer_attachment(&p_rm, cx);
                                            })),
                                        );
                                    }
                                    box_div.child(chips)
                                },
                            )
                            .when(self.editing_queue_item_id.is_some(), |box_div| {
                                box_div.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            Badge::new(
                                                a,
                                                "editing-queued-badge",
                                                "Editing queued prompt · Enter saves · Alt+Enter steers · Esc cancels",
                                            )
                                            .tone(Tone::Info),
                                        ),
                                )
                            })
                            .child(
                                div()
                                    .id("composer-editor-hitbox")
                                    .min_h(px(36.))
                                    .px(px(2.))
                                    .py(px(2.))
                                    .cursor_text()
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.composer_input
                                            .update(cx, |st, cx| st.focus(window, cx));
                                    }))
                                    .flex()
                                    .items_start()
                                    .gap(px(6.))
                                    .when(is_shell_mode, |row| {
                                        row.child(
                                            div()
                                                .pt(px(2.))
                                                .text_size(a.text_size(TextRole::Code))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(p.primary.gpui())
                                                .child("$"),
                                        )
                                    })
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Textarea::new(&self.composer_input)
                                                .aria_label(if is_shell_mode {
                                                    "Shell command input"
                                                } else {
                                                    "Prompt composer"
                                                })
                                                .appearance(false)
                                                .bordered(false)
                                                .px_0()
                                                .py(px(2.))
                                                .min_h(px(36.))
                                                .w_full()
                                                .text_size(a.text_size(if is_shell_mode {
                                                    TextRole::Code
                                                } else {
                                                    TextRole::Body
                                                })),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(28.))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(4.))
                                    .child(if is_shell_mode {
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Badge::new(a, "shell-mode-badge", "Shell (!)")
                                                    .tone(Tone::Warning),
                                            )
                                            .child(
                                                Text::new(a, "Enter runs · Esc exits")
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                    } else {
                                        let effort_suffix = active_variant
                                            .as_deref()
                                            .map(capitalize_first)
                                            .map(SharedString::from);
                                        div()
                                            .min_w_0()
                                            .flex()
                                            .items_center()
                                            .gap(px(2.))
                                            .overflow_hidden()
                                            .child(ghost_icon_dropdown(
                                                a,
                                                "composer-add-menu",
                                                RcIcon::Plus,
                                                "Add files, commands (/), context (@), or shell (!)",
                                                Anchor::BottomLeft,
                                                add_menu_actions,
                                            ))
                                            .child(ghost_chip_dropdown(
                                                a,
                                                "composer-agent-select",
                                                Some(mode_color),
                                                None,
                                                capitalize_first(&agent),
                                                true,
                                                true,
                                                "Writing mode (Ctrl+.)",
                                                Anchor::BottomLeft,
                                                agent_menu_actions,
                                            ))
                                            .when(!unified_model_menu.is_empty(), |row| {
                                                row.child(ghost_chip_dropdown_with_suffix(
                                                    a,
                                                    "composer-model-select",
                                                    None,
                                                    Some((RcIcon::Sparkles, Some(mode_color))),
                                                    truncate_chars(&model_label, 22),
                                                    effort_suffix.clone(),
                                                    true,
                                                    true,
                                                    "Model & reasoning effort",
                                                    Anchor::BottomLeft,
                                                    unified_model_menu,
                                                ))
                                            })
                                            .when(self.models.is_empty(), |row| {
                                                row.child(
                                                    div()
                                                        .px(px(5.))
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(4.))
                                                        .text_color(p.muted.gpui())
                                                        .child(RcIcon::Sparkles.render(px(13.)))
                                                        .child(
                                                            Text::new(
                                                                a,
                                                                truncate_chars(&model_label, 22),
                                                            )
                                                            .role(TextRole::Caption)
                                                            .muted(true),
                                                        ),
                                                )
                                            })
                                            .child(self.render_reasoning_footer_control(a, cx))
                                    })
                                    .child(
                                        div()
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.))
                                            .when(is_shell_mode, |row| {
                                                row.child(
                                                    Button::new(a, "btn-exit-shell", "Esc")
                                                        .variant(ButtonVariant::Ghost)
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(|app, _, _, cx| {
                                                            app.exit_shell_mode(cx);
                                                        })),
                                                )
                                            })
                                            .when(
                                                !is_shell_mode
                                                    && is_running
                                                    && !draft_now.trim().is_empty(),
                                                |row| {
                                                    let alt_label = match self.delivery_mode {
                                                        PromptDelivery::Steer => "Queue",
                                                        PromptDelivery::Queue => "Steer",
                                                    };
                                                    row.child(
                                                        Button::new(
                                                            a,
                                                            "btn-alt-delivery",
                                                            alt_label,
                                                        )
                                                        .variant(ButtonVariant::Ghost)
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(
                                                            |app, _, window, cx| {
                                                                app.send_prompt_with_alternate(
                                                                    true, window, cx,
                                                                );
                                                            },
                                                        )),
                                                    )
                                                },
                                            )
                                            .when(!is_shell_mode, |row| {
                                                row.child(
                                                    KitButton::new("composer-auto-approve")
                                                        .ghost()
                                                        .compact()
                                                        .with_size(Size::XSmall)
                                                        .selected(self.auto_approve)
                                                        .toggled(self.auto_approve)
                                                        .h(px(24.))
                                                        .px(px(6.))
                                                        .rounded(a.radius())
                                                        .text_color(if self.auto_approve {
                                                            p.ink.gpui()
                                                        } else {
                                                            p.muted.gpui()
                                                        })
                                                        .when(self.auto_approve, |btn| {
                                                            btn.bg(p.selected.gpui())
                                                        })
                                                        .accessibility_label(if self.auto_approve {
                                                            "Auto-approve enabled"
                                                        } else {
                                                            "Ask before running tools"
                                                        })
                                                        .tooltip(
                                                            "Toggle auto-approve (Ctrl+Shift+A)",
                                                        )
                                                        .on_click(cx.listener(
                                                            |app, _, window, cx| {
                                                                app.toggle_auto_approve(window, cx);
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(4.))
                                                                .child(RcIcon::Shield.render(px(13.)))
                                                                .child(
                                                                    Text::new(
                                                                        a,
                                                                        if self.auto_approve {
                                                                            "Auto"
                                                                        } else {
                                                                            "Ask"
                                                                        },
                                                                    )
                                                                    .role(TextRole::Caption)
                                                                    .medium(self.auto_approve)
                                                                    .muted(!self.auto_approve),
                                                                )
                                                                .child(
                                                                    RcIcon::ChevronDown
                                                                        .render(px(10.)),
                                                                ),
                                                        ),
                                                )
                                                .child(
                                                    KitButton::new("composer-voice-btn")
                                                        .ghost()
                                                        .compact()
                                                        .with_size(Size::XSmall)
                                                        .selected(self.voice_enabled)
                                                        .toggled(self.voice_enabled)
                                                        .size(px(24.))
                                                        .p_0()
                                                        .rounded(a.radius())
                                                        .text_color(if self.voice_enabled {
                                                            p.ink.gpui()
                                                        } else {
                                                            p.muted.gpui()
                                                        })
                                                        .when(self.voice_enabled, |btn| {
                                                            btn.bg(p.selected.gpui())
                                                        })
                                                        .accessibility_label("Toggle voice input")
                                                        .tooltip("Toggle voice input")
                                                        .on_click(cx.listener(|app, _, _, cx| {
                                                            app.voice_enabled = !app.voice_enabled;
                                                            app.persist_prefs();
                                                            cx.notify();
                                                        }))
                                                        .child(RcIcon::Microphone.render(px(14.))),
                                                )
                                            })
                                            .child({
                                                let has_draft = !draft_now.trim().is_empty()
                                                    || !self.composer_comments.is_empty()
                                                    || !self.composer_attachments.is_empty();
                                                let tip = if is_stopping {
                                                    "Stop generation & take back (Esc)"
                                                } else if is_shell_mode {
                                                    "Run shell command (Enter)"
                                                } else {
                                                    "Send (Enter · Shift+Enter for newline)"
                                                };
                                                let btn = KitButton::new("btn-send-prompt")
                                                    .compact()
                                                    .with_size(Size::Size(px(28.)))
                                                    .size(px(28.))
                                                    .p_0()
                                                    .rounded(px(999.))
                                                    .rounded_full()
                                                    .disabled(self.active_session.sending)
                                                    .accessibility_label(if is_stopping {
                                                        "Stop generation"
                                                    } else if is_shell_mode {
                                                        "Run shell command"
                                                    } else {
                                                        "Send prompt"
                                                    })
                                                    .tooltip(tip)
                                                    .on_click(cx.listener(
                                                        move |app, _, window, cx| {
                                                            if is_stopping {
                                                                app.stop_or_take_back(window, cx);
                                                            } else {
                                                                app.send_prompt(window, cx);
                                                            }
                                                        },
                                                    ))
                                                    .child(if is_stopping {
                                                        RcIcon::Stop.render(px(13.))
                                                    } else if is_shell_mode {
                                                        RcIcon::ArrowUndoDown.render(px(14.))
                                                    } else {
                                                        RcIcon::ArrowUp.render(px(15.))
                                                    });
                                                if is_stopping {
                                                    btn.danger()
                                                        .bg(p.danger.gpui())
                                                        .border_color(p.danger.gpui())
                                                        .text_color(p.on_primary.gpui())
                                                } else if has_draft {
                                                    btn.primary()
                                                        .bg(p.primary.gpui())
                                                        .border_color(p.primary.gpui())
                                                        .text_color(p.on_primary.gpui())
                                                } else {
                                                    btn.primary()
                                                        .bg(p.ink.gpui())
                                                        .border_color(p.ink.gpui())
                                                        .text_color(p.canvas.gpui())
                                                }
                                            }),
                                    ),
                            ),
                    ),
            );

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas.gpui())
            .flex()
            .flex_col()
            .child(header)
            .child(scroll_area)
            .child(dock_and_composer)
            .into_any_element()
    }

    fn render_task_activity_strip(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if self.active_session.todos.is_empty() {
            return div().into_any_element();
        }
        let p = a.palette();
        let s = a.spatial();
        let summary = summarize_todos(&self.active_session.todos);
        let mut counts = Vec::new();
        if summary.in_progress > 0 {
            counts.push(format!("{} active", summary.in_progress));
        }
        if summary.waiting > 0 {
            counts.push(format!("{} waiting", summary.waiting));
        }
        if summary.blocked > 0 {
            counts.push(format!("{} blocked", summary.blocked));
        }
        if summary.completed > 0 {
            counts.push(format!("{} done", summary.completed));
        }

        let mut container = div()
            .w_full()
            .rounded(a.radius())
            .bg(p.raised.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .px(s.inset_sm())
            .py(px(6.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                KitButton::new("task-activity-strip-toggle")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .w_full()
                    .h(px(24.))
                    .px(px(2.))
                    .rounded(a.radius())
                    .aria_expanded(self.todos_expanded)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.toggle_todos_expanded(cx);
                    }))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(s.gap_sm())
                                    .child(
                                        Text::new(a, "Task activity")
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(a, counts.join(" · "))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                Text::new(a, if self.todos_expanded { "⌃" } else { "⌄" })
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    ),
            );

        if self.todos_expanded {
            let mut list = div()
                .max_h(px(200.))
                .id("task-activity-list-scroll")
                .overflow_y_scroll()
                .pt(px(4.))
                .border_t_1()
                .border_color(p.border.gpui())
                .flex()
                .flex_col()
                .gap(px(4.));
            for (idx, todo) in self.active_session.todos.iter().take(40).enumerate() {
                let tone = match todo.status.as_str() {
                    "completed" => Tone::Success,
                    "in_progress" => Tone::Info,
                    "blocked" => Tone::Warning,
                    "cancelled" => Tone::Danger,
                    _ => Tone::Neutral,
                };
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div().flex_1().min_w_0().overflow_hidden().child(
                                Text::new(a, truncate_chars(todo.display_label(), 72))
                                    .role(TextRole::Caption)
                                    .muted(todo.status == "completed" || todo.status == "cancelled"),
                            ),
                        )
                        .child(
                            Badge::new(
                                a,
                                SharedString::from(format!("todo-status-{idx}")),
                                todo.status.clone(),
                            )
                            .tone(tone),
                        ),
                );
            }
            container = container.child(list);
        }

        container.into_any_element()
    }

    fn render_composer_popup(
        &self,
        a: &Appearance,
        popup: ComposerPopup,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let mut panel = div()
            .w_full()
            .rounded(a.radius())
            .bg(p.raised.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(px(4.));

        match popup {
            ComposerPopup::SlashCommands { query } => {
                let items = filter_slash_commands(&self.commands, &query);
                panel = panel.child(Eyebrow::new(a, "Slash Commands (/)"));
                if items.is_empty() {
                    panel = panel.child(
                        Text::new(a, "No matching commands")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, cmd) in items.into_iter().enumerate() {
                        let name = cmd.name.clone();
                        panel = panel.child(
                            KitButton::new(SharedString::from(format!("slash-opt-{idx}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .w_full()
                                .h(px(26.))
                                .px(px(6.))
                                .rounded(a.radius())
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.apply_slash_completion(name.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(s.gap_sm())
                                        .child(
                                            Text::new(a, format!("/{}", cmd.name))
                                                .role(TextRole::Code),
                                        )
                                        .when_some(cmd.description, |r, d| {
                                            r.child(
                                                Text::new(a, truncate_chars(&d, 56))
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                        }),
                                ),
                        );
                    }
                }
            }
            ComposerPopup::Mentions { query } => {
                let items = filter_mentions(
                    &query,
                    &self.references,
                    &self.skills,
                    &self.agents,
                    &self.recent_files,
                    &self.project_files,
                );
                panel = panel.child(Eyebrow::new(a, "Context Mentions (@)"));
                if items.is_empty() {
                    panel = panel.child(
                        Text::new(a, "No matching files, agents, or skills")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, m) in items.into_iter().enumerate() {
                        let ins = m.insert_text.clone();
                        panel = panel.child(
                            KitButton::new(SharedString::from(format!("mention-opt-{idx}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .w_full()
                                .h(px(26.))
                                .px(px(6.))
                                .rounded(a.radius())
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.apply_mention_item(ins.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(s.gap_sm())
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.))
                                                .child(
                                                    Badge::new(
                                                        a,
                                                        SharedString::from(format!("mkind-{idx}")),
                                                        m.kind,
                                                    )
                                                    .tone(Tone::Neutral),
                                                )
                                                .child(
                                                    Text::new(a, truncate_chars(&m.label, 48))
                                                        .role(TextRole::Code),
                                                ),
                                        )
                                        .child(
                                            Text::new(a, truncate_chars(&m.detail, 32))
                                                .role(TextRole::Caption)
                                                .muted(true),
                                        ),
                                ),
                        );
                    }
                }
            }
        }
        panel.into_any_element()
    }

    fn render_inbox_queue_strip(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if self.active_session.inbox.is_empty() {
            return div().into_any_element();
        }
        let s = a.spatial();
        let queue_len = self.active_session.inbox.len();
        let mut card = Card::new(a).child(Eyebrow::new(
            a,
            format!("Queued / Steering Prompts ({queue_len})"),
        ));
        for (idx, item) in self.active_session.inbox.iter().enumerate() {
            let preview = item.preview_text();
            let id_edit = item.id.clone();
            let text_edit = preview.clone();
            let id_undo = item.id.clone();
            let text_undo = preview.clone();
            let id_steer = item.id.clone();
            let id_cancel = item.id.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        KitButton::new(SharedString::from(format!("ibx-edit-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .flex_1()
                            .min_w_0()
                            .h(px(26.))
                            .px(px(4.))
                            .rounded(a.radius())
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.edit_queue_item_in_composer(
                                    id_edit.clone(),
                                    text_edit.clone(),
                                    window,
                                    cx,
                                );
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("ibx-del-{idx}")),
                                            item.delivery
                                                .clone()
                                                .unwrap_or_else(|| "queue".into()),
                                        )
                                        .tone(Tone::Info),
                                    )
                                    .child(
                                        Text::new(a, truncate_chars(&preview, 52))
                                            .role(TextRole::Caption),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .when(queue_len > 1, |row| {
                                row.child(icon_button(
                                    a,
                                    SharedString::from(format!("ibx-up-{idx}")),
                                    RcIcon::ArrowUp,
                                    "Move queued prompt up",
                                    false,
                                    idx == 0,
                                    cx.listener(move |app, _, _, cx| {
                                        if idx > 0 {
                                            app.move_queue_item(idx, idx - 1, cx);
                                        }
                                    }),
                                ))
                                .child(icon_button(
                                    a,
                                    SharedString::from(format!("ibx-down-{idx}")),
                                    RcIcon::ArrowDownToLine,
                                    "Move queued prompt down",
                                    false,
                                    idx + 1 >= queue_len,
                                    cx.listener(move |app, _, _, cx| {
                                        if idx + 1 < queue_len {
                                            app.move_queue_item(idx, idx + 1, cx);
                                        }
                                    }),
                                ))
                            })
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("ibx-steer-{idx}")),
                                    "Steer",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.promote_inbox_to_steer(id_steer.clone(), window, cx);
                                })),
                            )
                            .child(icon_button(
                                a,
                                SharedString::from(format!("ibx-undo-{idx}")),
                                RcIcon::Undo,
                                "Return queued prompt to draft",
                                false,
                                false,
                                cx.listener(move |app, _, window, cx| {
                                    app.undo_queue_item_to_draft(
                                        id_undo.clone(),
                                        text_undo.clone(),
                                        window,
                                        cx,
                                    );
                                }),
                            ))
                            .child(icon_button(
                                a,
                                SharedString::from(format!("ibx-cancel-{idx}")),
                                RcIcon::Trash,
                                "Remove queued prompt",
                                false,
                                false,
                                cx.listener(move |app, _, window, cx| {
                                    app.cancel_inbox_item(id_cancel.clone(), window, cx);
                                }),
                            )),
                    ),
            );
        }
        card.into_any_element()
    }

    fn render_goal_dialog(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let goal_state = self.active_session.goal.as_ref();
        let active = goal_state.is_some_and(|g| g.active);

        Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Eyebrow::new(a, "Autonomous /goal Runner"))
                    .child(
                        Button::new(a, "btn-close-goal", "Close")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.goal_dialog_open = false;
                                cx.notify();
                            })),
                    ),
            )
            .when_some(goal_state.and_then(|g| g.goal.clone()), |c, objective| {
                c.child(
                    Text::new(
                        a,
                        format!(
                            "Active goal ({}): {}",
                            goal_state
                                .and_then(|g| g.status.as_deref())
                                .unwrap_or("running"),
                            objective
                        ),
                    )
                    .role(TextRole::Caption)
                    .medium(true),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "goal-objective-input",
                        &self.goal_input,
                        "Goal objective",
                    )))
                    .child(
                        Button::new(a, "btn-start-goal", "Start /goal")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_session_goal(window, cx);
                            })),
                    )
                    .when(active, |r| {
                        r.child(
                            Button::new(a, "btn-pause-goal", "Pause")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.control_session_goal("pause", window, cx);
                                })),
                        )
                        .child(
                            Button::new(a, "btn-stop-goal", "Stop")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.control_session_goal("stop", window, cx);
                                })),
                        )
                    }),
            )
            .into_any_element()
    }
}

fn work_summary_matches(summary: &str, steps: &[crate::state::ToolStep], needle: &str) -> bool {
    summary.to_lowercase().contains(needle)
        || steps.iter().any(|step| {
            step.name.to_lowercase().contains(needle)
                || step
                    .detail
                    .as_deref()
                    .is_some_and(|d| d.to_lowercase().contains(needle))
        })
}

fn timeline_entry_matches(entry: &TimelineEntry, needle: &str) -> bool {
    match entry {
        TimelineEntry::User { text, .. }
        | TimelineEntry::AssistantReply { text, .. }
        | TimelineEntry::SystemNote { text } => text.to_lowercase().contains(needle),
        TimelineEntry::WorkSummary { summary, steps, .. } => {
            work_summary_matches(summary, steps, needle)
        }
    }
}

fn extract_draft_mentions(draft: &str) -> Vec<String> {
    let mut mentions = Vec::new();
    for word in draft.split_whitespace() {
        if let Some(raw) = word.strip_prefix('@')
            && !raw.is_empty()
            && !raw.starts_with('@')
        {
            let token = raw.to_owned();
            if !mentions.contains(&token) {
                mentions.push(token);
            }
        }
    }
    mentions
}
