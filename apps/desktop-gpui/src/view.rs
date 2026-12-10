//! Canonical `@reddb-io/design-system` GPUI view for Redcode Desktop (M0–M8: zero hardcoded
//! colors, powered by `ApplicationWorkspace`, `SidebarRail`, `SidebarPanel`, `WorkspaceTabs`,
//! `SplitView`, `Toolbar`, `CommandPalette`, and DS spatial/palette tokens).

use crate::app::{
    InterruptSession, PromptHistoryNext, PromptHistoryPrev, RedcodeDesktop, RefreshAll,
    ReopenClosedTab, SendPrompt, ToggleThreadSearch,
};
use crate::composer::{ComposerPopup, detect_composer_popup, filter_mentions, filter_slash_commands};
use crate::markdown::render_markdown_body;
use crate::state::{
    AgentsView, ConnectionState, InspectorTab, Page, SidebarMode, TimelineEntry,
    compute_context_percent, directory_basename, format_relative_age, group_sessions_by_project,
    monogram, online_worker_count, project_timeline, session_display_title, summarize_todos,
    truncate_chars,
};
use redcode_client::{ModelRef, PromptDelivery};
use reddb_design_system_gpui::{
    Appearance, ButtonStyle, ControlSize, IconName, Scheme, TextRole,
    app::{
        CommandPalette, OpenCommandPalette, SidebarPanel, SidebarRailItem, SplitView, ToolbarItem,
        WorkspaceDocuments, WorkspaceTab, WorkspaceTabEvent,
    },
    base::{
        Alert, Badge, Button, ButtonVariant, Card, DropdownMenu, EmptyState, Eyebrow, MenuAction,
        StatusIndicator, Text, Tone,
    },
    gpui::{
        component::{TitleBar, input::Textarea},
        prelude::FluentBuilder as _,
        *,
    },
};

const RAIL_HOME: usize = 0;
const RAIL_SERVER: usize = 1;
const RAIL_AGENTS: usize = 2;
const RAIL_SETTINGS: usize = 3;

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
            .on_action(cx.listener(|app, _: &RefreshAll, window, cx| {
                app.refresh_all(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ReopenClosedTab, window, cx| {
                app.reopen_closed_tab(window, cx);
            }))
            .on_action(cx.listener(|app, _: &ToggleThreadSearch, _, cx| {
                app.thread_search_open = !app.thread_search_open;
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
                } else if app.goal_dialog_open {
                    app.goal_dialog_open = false;
                    cx.notify();
                } else if app.thread_search_open {
                    app.thread_search_open = false;
                    cx.notify();
                } else {
                    app.interrupt_active_session(window, cx);
                }
            }))
            .child(titlebar)
            .when_some(self.status_banner.clone(), |root, msg| {
                root.child(self.render_status_banner(&a, msg, cx))
            })
            .child(div().flex_1().min_h_0().w_full().child(body))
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
        let s = a.spatial();
        let scheme_label = match a.scheme() {
            Scheme::Dark => "Light",
            Scheme::Light => "Dark",
        };
        let back_disabled = !self.can_go_back();
        let fwd_disabled = !self.can_go_forward();

        TitleBar::new()
            .h(px(34.))
            .bg(p.sunken.gpui())
            .border_color(p.border.gpui())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(a.brand_mark())
                    .child(
                        Button::new(a, "tb-sidebar", "Sidebar")
                            .variant(if self.sidebar_open {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.toggle_sidebar(cx);
                            })),
                    )
                    .child(
                        Button::new(a, "tb-back", "←")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .disabled(back_disabled)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.navigate_back(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "tb-forward", "→")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .disabled(fwd_disabled)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.navigate_forward(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "tb-new-session", "+ New")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.create_session_in(None, None, window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .mr_2()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        Button::new(a, "tb-palette", "Ctrl+K")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.palette_open = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(a, "tb-inspector", "Inspector")
                            .variant(if self.inspector_open {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.toggle_inspector(cx);
                            })),
                    )
                    .child(
                        Button::new(a, "tb-scheme", scheme_label)
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.toggle_scheme(cx);
                            })),
                    ),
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

    fn render_application_workspace(
        &mut self,
        a: &Appearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let icon_size = a.spatial().icon_size_sm();
        let pending_count =
            self.active_session.permissions.len() + self.active_session.forms.len();
        let online_workers = self.workers.as_ref().map_or(0, online_worker_count);

        let mut home_item =
            SidebarRailItem::new(RAIL_HOME, "Home", IconName::Code.render(icon_size));
        if pending_count > 0 {
            home_item = home_item.badge(pending_count, "Pending session approvals");
        }
        let mut server_item =
            SidebarRailItem::new(RAIL_SERVER, "Server", IconName::Database.render(icon_size));
        if online_workers > 0 {
            server_item = server_item.badge(online_workers, "Online workers");
        }
        let agents_item =
            SidebarRailItem::new(RAIL_AGENTS, "Agents", IconName::Play.render(icon_size));
        let settings_item =
            SidebarRailItem::new(RAIL_SETTINGS, "Settings", IconName::Plug.render(icon_size));

        let selected_rail = match self.page {
            Page::Threads => Some(RAIL_HOME),
            Page::Workers => Some(RAIL_SERVER),
            Page::Harnesses => Some(RAIL_AGENTS),
            Page::Connection => Some(RAIL_SETTINGS),
        };
        let rail_weak = cx.entity().downgrade();
        let rail_view = self.rail.render(
            a,
            vec![home_item, server_item, agents_item, settings_item],
            selected_rail,
            move |id, window, cx| {
                let _ = rail_weak.update(cx, |app, cx| {
                    match id {
                        RAIL_HOME => app.page = Page::Threads,
                        RAIL_SERVER => {
                            app.page = Page::Workers;
                            app.select_agents_view(AgentsView::Servers, window, cx);
                        }
                        RAIL_AGENTS => {
                            app.page = Page::Harnesses;
                            let v = app.agents_view;
                            app.load_agents_view_data(v, window, cx);
                        }
                        _ => {
                            app.page = Page::Connection;
                            let s = app.settings_section;
                            app.load_settings_section_data(s, window, cx);
                        }
                    }
                    cx.notify();
                });
            },
            cx,
        );

        let sidebar_view = if self.page == Page::Threads && self.sidebar_open {
            Some(self.render_sessions_sidebar_panel(a, cx))
        } else {
            None
        };
        let sidebar_width = self.sidebar_width;
        let resize_weak = cx.entity().downgrade();

        match self.page {
            Page::Threads => {
                // Build canonical `WorkspaceTab` list from `self.open_tabs`.
                let tab_ids: Vec<String> = self
                    .open_tabs
                    .iter()
                    .filter(|id| self.sessions.iter().any(|s| &s.id == *id))
                    .cloned()
                    .collect();
                let tabs: Vec<WorkspaceTab> = tab_ids
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, id)| {
                        let session = self.sessions.iter().find(|s| &s.id == id)?;
                        let mut tab = WorkspaceTab::new(
                            idx,
                            truncate_chars(&session_display_title(session), 26),
                        );
                        tab.busy = self.active_sessions.contains(id)
                            || (self.selected_session_id.as_deref() == Some(id.as_str())
                                && self.active_session.sending);
                        Some(tab)
                    })
                    .collect();
                let selected_idx = self
                    .selected_session_id
                    .as_deref()
                    .and_then(|sid| tab_ids.iter().position(|id| id == sid));

                let active_panel = selected_idx.map(|idx| {
                    let content = self.render_thread_with_inspector(a, window, cx);
                    (idx, content)
                });
                let empty = div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        EmptyState::new(a, "workspace-empty-sessions", "No session open")
                            .description(
                                "Pick a session from the sidebar, press + New, or open a folder.",
                            ),
                    );

                let tab_weak = cx.entity().downgrade();
                let tab_ids_cb = tab_ids.clone();
                let mut docs = WorkspaceDocuments::new(&tabs, selected_idx, empty, move |ev, w, cx| {
                    let _ = tab_weak.update(cx, |app, cx| match ev {
                        WorkspaceTabEvent::Select(idx) => {
                            if let Some(sid) = tab_ids_cb.get(idx).cloned() {
                                app.select_session(sid, w, cx);
                            }
                        }
                        WorkspaceTabEvent::Close(idx) => {
                            if let Some(sid) = tab_ids_cb.get(idx).cloned() {
                                app.close_tab(&sid, w, cx);
                            }
                        }
                    });
                });
                if let Some((idx, panel)) = active_panel {
                    docs = docs.panel(idx, panel);
                }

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
                frame.documents(docs, a, cx)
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
            .p(s.inset_sm())
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().flex_1().min_w_0().child(a.field(
                "sidebar-filter-sessions",
                &self.session_filter_input,
                "Filter sessions",
            )))
            .child(
                Button::new(a, "sidebar-open-folder", "+")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.choose_project_folder(window, cx);
                    })),
            );

        let controls = div()
            .px(s.inset_sm())
            .pb(s.gap_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                a.button(
                    "mode-attention",
                    "By attention",
                    ButtonStyle::Segment {
                        selected: self.sidebar_mode == SidebarMode::Attention,
                    },
                    None,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.sidebar_mode = SidebarMode::Attention;
                    cx.notify();
                })),
            )
            .child(
                a.button(
                    "mode-project",
                    "By project",
                    ButtonStyle::Segment {
                        selected: self.sidebar_mode == SidebarMode::ByProject,
                    },
                    None,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.sidebar_mode = SidebarMode::ByProject;
                    cx.notify();
                })),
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
            list = list.child(Eyebrow::new(a, "Projects"));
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
                        .rounded(a.radius())
                        .hover(|st| st.bg(p.hover.gpui()))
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
                                    Text::new(a, if collapsed { "›" } else { "⌄" })
                                        .role(TextRole::Caption)
                                        .muted(true),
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
                            div()
                                .id(SharedString::from(format!("ses-row-{sid}")))
                                .pl(px(22.))
                                .pr(px(8.))
                                .py(px(5.))
                                .rounded(a.radius())
                                .bg(if active {
                                    p.selected.gpui()
                                } else {
                                    transparent_black()
                                })
                                .hover(|st| {
                                    st.bg(if active {
                                        p.selected.gpui()
                                    } else {
                                        p.hover.gpui()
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
                                    row.child(Text::new(a, age).role(TextRole::Caption).muted(true))
                                }),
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
                            div()
                                .id(SharedString::from(format!("rec-{sid}")))
                                .px(px(6.))
                                .py(px(5.))
                                .rounded(a.radius())
                                .bg(if active {
                                    p.selected.gpui()
                                } else {
                                    transparent_black()
                                })
                                .hover(|st| st.bg(p.hover.gpui()))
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
                                                    div().flex_1().min_w_0().overflow_hidden().child(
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
                                            Text::new(a, sub).role(TextRole::Caption).muted(true),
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
                    div()
                        .id(SharedString::from(format!("att-{sid}")))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(a.radius())
                        .bg(if active {
                            p.selected.gpui()
                        } else {
                            transparent_black()
                        })
                        .hover(|st| st.bg(p.hover.gpui()))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_session(sid_click.clone(), window, cx);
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
                                                .muted(!active && !needs_attention && !is_running),
                                        ),
                                )
                                .when(!age.is_empty(), |r| {
                                    r.child(Text::new(a, age).role(TextRole::Caption).muted(true))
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
        let thread = self.render_thread_pane(a, cx);
        if !self.inspector_open {
            return thread;
        }
        let inspector = self.render_workbench_pane(a, cx);

        let viewport_w = window.viewport_size().width;
        let reserved = px(64.) + if self.sidebar_open { self.sidebar_width } else { px(0.) };
        let available = (viewport_w - reserved).max(px(640.));
        let min_thread = px(380.);
        let max_thread = (available - px(280.)).max(min_thread);
        let thread_extent = (available - self.inspector_width).clamp(min_thread, max_thread);
        let avail_for_cb = available;
        let weak = cx.entity().downgrade();

        SplitView::new(
            "thread-inspector-split",
            "Resize inspector panel",
            Axis::Horizontal,
            thread_extent,
            min_thread..=max_thread,
            self.inspector_divider.clone(),
        )
        .render(thread, inspector, move |new_thread_w, _, cx| {
            let new_insp = (avail_for_cb - new_thread_w).clamp(px(280.), px(720.));
            let _ = weak.update(cx, |app, cx| {
                app.set_inspector_width(new_insp, cx);
            });
        })
        .into_any_element()
    }

    fn render_thread_pane(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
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
        let project_name = directory_basename(&session.location.directory);
        let diff_count = self.active_session.diffs.len();
        let is_running =
            self.active_sessions.contains(&session.id) || self.active_session.sending;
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
        let session_actions = vec![
            MenuAction::new("Rename Session…", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.begin_rename_session(sid_rename.clone(), w, cx);
                    });
                }
            }),
            MenuAction::new("Fork Session", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.fork_active_session(w, cx);
                    });
                }
            }),
            MenuAction::new("Copy Session ID", {
                let weak = menu_weak.clone();
                move |_, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.copy_active_session_id(cx);
                    });
                }
            }),
            MenuAction::new(notices_label, {
                let weak = menu_weak.clone();
                move |_, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.toggle_system_notices(cx);
                    });
                }
            }),
            MenuAction::new("Archive Session", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.archive_session(sid_archive.clone(), w, cx);
                    });
                }
            }),
            MenuAction::new("Delete Session", {
                let weak = menu_weak.clone();
                move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.delete_session(sid_delete.clone(), w, cx);
                    });
                }
            }),
        ];

        let toolbar_items = vec![
            ToolbarItem::new(
                1,
                a.button(
                    "tb-review",
                    if diff_count > 0 {
                        format!("Review ({diff_count})")
                    } else {
                        "Review".into()
                    },
                    ButtonStyle::Segment {
                        selected: self.inspector_open && self.inspector_tab == InspectorTab::Review,
                    },
                    None,
                )
                .on_click(cx.listener(|app, _, window, cx| {
                    app.open_inspector_ext(InspectorTab::Review, window, cx);
                })),
            ),
            ToolbarItem::new(
                2,
                a.button(
                    "tb-term",
                    "Terminal",
                    ButtonStyle::Segment {
                        selected: self.inspector_open
                            && self.inspector_tab == InspectorTab::Terminal,
                    },
                    None,
                )
                .on_click(cx.listener(|app, _, window, cx| {
                    app.open_inspector_ext(InspectorTab::Terminal, window, cx);
                })),
            ),
            ToolbarItem::new(
                3,
                a.button("tb-stop", "Stop", ButtonStyle::Outline, None).on_click(
                    cx.listener(|app, _, window, cx| {
                        app.interrupt_active_session(window, cx);
                    }),
                ),
            ),
        ];

        let header = div()
            .flex_none()
            .px(s.inset_md())
            .py(px(6.))
            .border_b_1()
            .border_color(p.border.gpui())
            .bg(p.canvas.gpui())
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_md())
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, agent.clone())
                                    .role(TextRole::Caption)
                                    .medium(true),
                            )
                            .when_some(context_pct, |row, pct| {
                                let tone = if pct >= 85 {
                                    Tone::Danger
                                } else if pct >= 65 {
                                    Tone::Warning
                                } else {
                                    Tone::Neutral
                                };
                                row.child(
                                    Badge::new(a, "session-ctx-pct", format!("{pct}% ctx"))
                                        .tone(tone),
                                )
                            })
                            .when_some(cost_label, |row, cost| {
                                row.child(Text::new(a, cost).role(TextRole::Caption).muted(true))
                            })
                            .when(is_running, |row| {
                                row.child(StatusIndicator::new(a, "Running").tone(Tone::Success))
                            })
                            .when(!is_running && has_pending_requests, |row| {
                                row.child(
                                    StatusIndicator::new(a, "Waiting approval").tone(Tone::Warning),
                                )
                            })
                            .child(
                                div().flex_1().min_w_0().overflow_hidden().child(
                                    Text::new(
                                        a,
                                        truncate_chars(&session_display_title(session), 34),
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(self.thread_toolbar.render(a, toolbar_items, cx))
                            .child(DropdownMenu::new(
                                a,
                                "session-actions-menu",
                                "•••",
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
                        .child(
                            Button::new(a, "btn-close-thread-search", "Close")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.thread_search_open = false;
                                    cx.notify();
                                })),
                        ),
                )
            });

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
                .filter(|entry| match entry {
                    TimelineEntry::User { text }
                    | TimelineEntry::AssistantReply { text, .. }
                    | TimelineEntry::SystemNote { text } => {
                        text.to_lowercase().contains(&search_needle)
                    }
                    TimelineEntry::WorkSummary { summary, .. } => {
                        summary.to_lowercase().contains(&search_needle)
                    }
                })
                .collect()
        };
        let mut column = div()
            .w_full()
            .max_w(px(740.))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(18.))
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
            column = column.child(
                EmptyState::new(a, "empty-thread", session_display_title(session))
                    .description("Ask anything below with Ctrl+Enter (Shift+Enter for new line)."),
            );
        } else {
            for entry in filtered_entries {
                match entry {
                    TimelineEntry::User { text } => {
                        column = column.child(
                            div()
                                .w_full()
                                .py(px(4.))
                                .flex()
                                .items_start()
                                .gap(s.gap_sm())
                                .child(Text::new(a, ">").role(TextRole::Body).muted(true))
                                .child(div().flex_1().min_w_0().child(Text::new(a, text).role(TextRole::Body))),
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
                        );

                        if expanded {
                            let mut step_list = div()
                                .w_full()
                                .pl(s.inset_sm())
                                .border_l_1()
                                .border_color(p.border.gpui())
                                .flex()
                                .flex_col()
                                .gap(px(4.));
                            for step in steps {
                                let dot_color = match step.status.as_str() {
                                    "completed" => p.success.gpui(),
                                    "error" => p.danger.gpui(),
                                    _ => p.muted.gpui(),
                                };
                                step_list = step_list.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(s.gap_sm())
                                        .child(div().size(px(5.)).rounded_full().bg(dot_color))
                                        .child(Text::new(a, step.name).role(TextRole::Code))
                                        .when_some(step.detail, |r, det| {
                                            r.child(
                                                div().flex_1().min_w_0().overflow_hidden().child(
                                                    Text::new(a, det)
                                                        .role(TextRole::Caption)
                                                        .muted(true),
                                                ),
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
                                .gap(px(6.))
                                .child(render_markdown_body(a, &id, &text))
                                .child(Text::new(a, footer).role(TextRole::Caption).muted(true)),
                        );
                    }
                    TimelineEntry::SystemNote { text } => {
                        column = column.child(
                            Text::new(a, text).role(TextRole::Caption).muted(true),
                        );
                    }
                }
            }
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

        // Build DS DropdownMenu items for Agent, Model, and Reasoning Effort.
        let agent_weak = cx.entity().downgrade();
        let mut agent_choices: Vec<(String, String)> = self
            .agents
            .iter()
            .filter(|ag| !ag.hidden && ag.mode.as_deref() != Some("subagent"))
            .map(|ag| (ag.id.clone(), ag.name.clone()))
            .collect();
        if agent_choices.is_empty() {
            for fallback in ["creator", "build", "plan", "review"] {
                agent_choices.push((fallback.to_owned(), fallback.to_owned()));
            }
        }
        let agent_menu_actions: Vec<MenuAction> = agent_choices
            .into_iter()
            .map(|(id, name)| {
                let weak = agent_weak.clone();
                let label = if id == agent {
                    format!("✓ {name}")
                } else {
                    name
                };
                MenuAction::new(label, move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.switch_agent(id.clone(), w, cx);
                    });
                })
            })
            .collect();

        let model_weak = cx.entity().downgrade();
        let enabled_models: Vec<&redcode_client::ModelInfo> = self
            .models
            .iter()
            .filter(|m| m.enabled)
            .take(28)
            .collect();
        let model_menu_actions: Vec<MenuAction> = enabled_models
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
                let display = if is_current {
                    format!("✓ {} · {}", m.name, m.provider_id)
                } else {
                    format!("{} · {}", m.name, m.provider_id)
                };
                MenuAction::new(display, move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.switch_model(ModelRef::new(pid.clone(), mid.clone(), None), w, cx);
                    });
                })
            })
            .collect();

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
        let variant_menu_actions: Vec<MenuAction> = if current_model_variants.is_empty() {
            Vec::new()
        } else {
            let mut items = vec![MenuAction::new(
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
                items.push(MenuAction::new(label, move |w, cx| {
                    let _ = weak.update(cx, |app, cx| {
                        app.switch_reasoning_variant(Some(v.clone()), w, cx);
                    });
                }));
            }
            items
        };

        let draft_now = self.composer_input.read(cx).value().to_string();
        let active_popup = detect_composer_popup(&draft_now);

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
                    .child(self.render_task_activity_strip(a, cx))
                    .child(self.render_inbox_queue_strip(a, cx))
                    .when(self.goal_dialog_open, |col| {
                        col.child(self.render_goal_dialog(a, cx))
                    })
                    .child(self.render_full_interaction_dock(a, cx))
                    .when_some(active_popup, |col, popup| {
                        col.child(self.render_composer_popup(a, popup, cx))
                    })
                    .child(
                        div()
                            .w_full()
                            .rounded(a.panel_radius())
                            .bg(p.raised.gpui())
                            .border_1()
                            .border_color(a.workspace_colors().edge.gpui())
                            .px(s.inset_md())
                            .py(s.inset_sm())
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .when(!self.composer_attachments.is_empty(), |box_div| {
                                let mut chips = div().flex().flex_wrap().gap(px(4.));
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
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .pt(px(4.))
                                            .child(Text::new(a, ">").role(TextRole::Body).muted(true)),
                                    )
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Textarea::new(&self.composer_input)
                                                .appearance(false)
                                                .bordered(false)
                                                .w_full()
                                                .text_size(a.text_size(TextRole::Body)),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(s.gap_sm())
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Button::new(a, "composer-attach", "+ Attach")
                                                    .variant(ButtonVariant::Ghost)
                                                    .size(ControlSize::Sm)
                                                    .on_click(cx.listener(|app, _, window, cx| {
                                                        app.pick_composer_attachments(window, cx);
                                                    })),
                                            )
                                            .child(
                                                Button::new(a, "composer-goal-btn", "/goal")
                                                    .variant(if self.goal_dialog_open {
                                                        ButtonVariant::Secondary
                                                    } else {
                                                        ButtonVariant::Ghost
                                                    })
                                                    .size(ControlSize::Sm)
                                                    .on_click(cx.listener(|app, _, window, cx| {
                                                        app.goal_dialog_open =
                                                            !app.goal_dialog_open;
                                                        if app.goal_dialog_open
                                                            && let Some(sid) =
                                                                app.selected_session_id.clone()
                                                        {
                                                            app.reload_session_goal(
                                                                sid, window, cx,
                                                            );
                                                        }
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(DropdownMenu::new(
                                                a,
                                                "composer-agent-select",
                                                format!("● {agent}"),
                                                agent_menu_actions,
                                            ))
                                            .when(!model_menu_actions.is_empty(), |row| {
                                                row.child(DropdownMenu::new(
                                                    a,
                                                    "composer-model-select",
                                                    truncate_chars(&model_label, 22),
                                                    model_menu_actions,
                                                ))
                                            })
                                            .when(self.models.is_empty(), |row| {
                                                row.child(
                                                    Text::new(a, truncate_chars(&model_label, 22))
                                                        .role(TextRole::Caption)
                                                        .muted(true),
                                                )
                                            })
                                            .when(!variant_menu_actions.is_empty(), |row| {
                                                row.child(DropdownMenu::new(
                                                    a,
                                                    "composer-effort-select",
                                                    active_variant
                                                        .clone()
                                                        .unwrap_or_else(|| "Effort".into()),
                                                    variant_menu_actions,
                                                ))
                                            })
                                            .child(
                                                a.button(
                                                    "composer-auto-approve",
                                                    if self.auto_approve {
                                                        "Auto-approve"
                                                    } else {
                                                        "Ask"
                                                    },
                                                    ButtonStyle::Segment {
                                                        selected: self.auto_approve,
                                                    },
                                                    None,
                                                )
                                                .on_click(cx.listener(|app, _, window, cx| {
                                                    app.toggle_auto_approve(window, cx);
                                                })),
                                            )
                                            .when(is_running, |row| {
                                                row.child(
                                                    a.button(
                                                        "composer-delivery-mode",
                                                        match self.delivery_mode {
                                                            PromptDelivery::Steer => "Steer",
                                                            PromptDelivery::Queue => "Queue",
                                                        },
                                                        ButtonStyle::Segment {
                                                            selected: self.delivery_mode
                                                                == PromptDelivery::Steer,
                                                        },
                                                        None,
                                                    )
                                                    .on_click(cx.listener(|app, _, _, cx| {
                                                        app.toggle_delivery_mode(cx);
                                                    })),
                                                )
                                            })
                                            .child(
                                                Text::new(a, project_name)
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            ),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            "btn-send-prompt",
                                            if self.active_session.sending {
                                                "Sending…"
                                            } else if is_running {
                                                match self.delivery_mode {
                                                    PromptDelivery::Steer => "Steer ↑",
                                                    PromptDelivery::Queue => "Queue ↑",
                                                }
                                            } else {
                                                "Send ↑"
                                            },
                                        )
                                        .variant(ButtonVariant::Primary)
                                        .size(ControlSize::Sm)
                                        .disabled(self.active_session.sending)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.send_prompt(window, cx);
                                        })),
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
                div()
                    .id("task-activity-strip-toggle")
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.toggle_todos_expanded(cx);
                    }))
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
                            div()
                                .id(SharedString::from(format!("slash-opt-{idx}")))
                                .px(px(6.))
                                .py(px(4.))
                                .rounded(a.radius())
                                .hover(|st| st.bg(p.hover.gpui()))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_sm())
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.apply_slash_completion(name.clone(), window, cx);
                                }))
                                .child(Text::new(a, format!("/{}", cmd.name)).role(TextRole::Code))
                                .when_some(cmd.description, |r, d| {
                                    r.child(
                                        Text::new(a, truncate_chars(&d, 56))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    )
                                }),
                        );
                    }
                }
            }
            ComposerPopup::Mentions { query } => {
                let items =
                    filter_mentions(&query, &self.project_files, &self.agents, &self.skills);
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
                            div()
                                .id(SharedString::from(format!("mention-opt-{idx}")))
                                .px(px(6.))
                                .py(px(4.))
                                .rounded(a.radius())
                                .hover(|st| st.bg(p.hover.gpui()))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_sm())
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.apply_mention_item(ins.clone(), window, cx);
                                }))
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
        let mut card = Card::new(a).child(Eyebrow::new(
            a,
            format!("Queued / Steering Prompts ({})", self.active_session.inbox.len()),
        ));
        for (idx, item) in self.active_session.inbox.iter().enumerate() {
            let id_steer = item.id.clone();
            let id_cancel = item.id.clone();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("ibx-del-{idx}")),
                                    item.delivery.clone().unwrap_or_else(|| "queue".into()),
                                )
                                .tone(Tone::Info),
                            )
                            .child(
                                Text::new(a, truncate_chars(&item.preview_text(), 52))
                                    .role(TextRole::Caption),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(4.))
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
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("ibx-cancel-{idx}")),
                                    "Cancel",
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.cancel_inbox_item(id_cancel.clone(), window, cx);
                                })),
                            ),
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
