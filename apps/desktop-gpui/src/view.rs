//! GPUI rendering views for `redcode-desktop`, composed from `@reddb-io/design-system` GPUI kits.

use crate::app::{InterruptSession, RedcodeDesktop, RefreshAll, SendPrompt};
use crate::daemon::format_terminal_lines;
use crate::diff::parse_unified_patch;
use crate::forms::{extract_checkpoint_details, option_is_recommended};
use crate::markdown::render_markdown_body;
use crate::state::{
    ConnectionState, Page, ThreadTab, build_tunnel_connect_command, group_sessions_by_project,
    harness_driver_label, installed_harness_count, online_worker_count, session_display_title,
    tunnel_worker_count,
};
use redcode_client::{AssistantContent, FormField, FormInfo, PermissionReply, SessionMessage};
use reddb_design_system_gpui::{
    ControlSize, Density, MotionLevel, Scheme, TextRole,
    app::{
        ApplicationShell, ApprovalPrompt, ChatMessage, CommandPalette, Diff, NavItem,
        OpenCommandPalette, Pill, PropertyPanel, ToolActivity,
    },
    base::{
        Alert, Avatar, Badge, Button, ButtonVariant, Card, Divider, EmptyState, Eyebrow, Heading,
        StatusIndicator, Text, Tone,
    },
    data::TerminalSession,
    gpui::{component::TitleBar, prelude::FluentBuilder as _, *},
};

impl Render for RedcodeDesktop {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = self.skin.clone();
        let page_view = match self.page {
            Page::Threads => self.render_threads_page(&a, cx),
            Page::Workers => self.render_workers_page(&a, cx),
            Page::Harnesses => self.render_harnesses_page(&a, cx),
            Page::Connection => self.render_connection_page(&a, cx),
        };

        let palette_actions = self.build_palette_actions(cx);
        let palette_entity = cx.entity().downgrade();

        self.skin
            .canvas()
            .size_full()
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
            .child(self.render_titlebar(&a, cx))
            .child(
                div().flex_1().min_h_0().w_full().child(
                    ApplicationShell::new(&a)
                        .sidebar(self.render_sidebar(&a, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .w_full()
                                .flex()
                                .flex_col()
                                .when_some(self.status_banner.clone(), |root, msg| {
                                    root.child(
                                        div()
                                            .px(a.spatial().inset_md())
                                            .pt(a.spatial().gap_sm())
                                            .child(
                                                Alert::new(&a, "status-banner", msg)
                                                    .tone(Tone::Info),
                                            ),
                                    )
                                })
                                .child(page_view),
                        ),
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
    fn render_titlebar(
        &self,
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> TitleBar {
        let p = a.palette();
        let (conn_label, conn_tone) = match &self.connection {
            ConnectionState::Connected(info) => (
                format!(
                    "v{}{}",
                    info.version,
                    if self.sse_connected { " · live" } else { "" }
                ),
                Tone::Success,
            ),
            ConnectionState::Connecting => ("connecting…".into(), Tone::Info),
            ConnectionState::Disconnected(_) => ("offline".into(), Tone::Danger),
        };
        let scheme_label = match a.scheme() {
            Scheme::Dark => "Light",
            Scheme::Light => "Dark",
        };

        TitleBar::new()
            .h(px(34.))
            .bg(p.sunken.gpui())
            .border_color(p.border.gpui())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(a.spatial().gap_sm())
                    .child(a.brand_mark())
                    .child(Text::new(a, "Redcode").role(TextRole::Body).medium(true))
                    .child(Pill::new(a, conn_label).tone(conn_tone)),
            )
            .child(
                div()
                    .mr_2()
                    .flex()
                    .items_center()
                    .gap(a.spatial().gap_sm())
                    .when(matches!(self.connection, ConnectionState::Disconnected(_)), |bar| {
                        bar.child(
                            Button::new(
                                a,
                                "titlebar-start-daemon",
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
                        Button::new(a, "titlebar-palette", "Ctrl+K")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.palette_open = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(a, "titlebar-refresh", "Refresh")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.refresh_all(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "titlebar-scheme", scheme_label)
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.toggle_scheme(cx);
                            })),
                    ),
            )
    }

    fn render_sidebar(
        &self,
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let p = a.palette();

        let worker_badge = self
            .workers
            .as_ref()
            .map(|w| format!("{}/{}", online_worker_count(w), w.workers.len()))
            .unwrap_or_else(|| "0".into());
        let harness_badge = self
            .harnesses
            .as_ref()
            .map(|h| installed_harness_count(h).to_string())
            .unwrap_or_else(|| "0".into());

        let groups = group_sessions_by_project(&self.sessions);

        let mut sessions_list = div()
            .id("sidebar-sessions-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(s.gap_sm());

        if groups.is_empty() {
            sessions_list = sessions_list.child(
                Text::new(a, "No sessions loaded yet.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for (g_idx, group) in groups.into_iter().enumerate() {
                let group_dir = group.directory.clone();
                sessions_list = sessions_list.child(
                    div()
                        .id(SharedString::from(format!("proj-group-{g_idx}")))
                        .pt(if g_idx == 0 { px(0.) } else { s.gap_sm() })
                        .cursor_pointer()
                        .on_click(cx.listener(move |app, _, window, cx| {
                            let dir = group_dir.clone();
                            app.new_session_dir_input
                                .update(cx, |field, cx| field.set_value(dir, window, cx));
                        }))
                        .child(Eyebrow::new(a, group.label)),
                );
                for session in group.sessions {
                    let sid = session.id.clone();
                    let active = self.page == Page::Threads
                        && self.selected_session_id.as_deref() == Some(sid.as_str());
                    let title = session_display_title(&session);
                    let mut item = NavItem::new(a, SharedString::from(format!("ses-{sid}")), title)
                        .active(active)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_session(sid.clone(), window, cx);
                        }));
                    if let Some(agent) = session.agent.as_deref() {
                        item = item.badge(agent.to_owned());
                    }
                    sessions_list = sessions_list.child(item);
                }
            }
        }

        div()
            .w(px(276.))
            .h_full()
            .bg(p.sunken.gpui())
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        NavItem::new(a, "nav-threads", "Threads")
                            .badge(self.sessions.len().to_string())
                            .active(self.page == Page::Threads)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.page = Page::Threads;
                                cx.notify();
                            })),
                    )
                    .child(
                        NavItem::new(a, "nav-workers", "Workers & K8s")
                            .badge(worker_badge)
                            .active(self.page == Page::Workers)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.page = Page::Workers;
                                cx.notify();
                            })),
                    )
                    .child(
                        NavItem::new(a, "nav-harnesses", "Harnesses (ACP)")
                            .badge(harness_badge)
                            .active(self.page == Page::Harnesses)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.page = Page::Harnesses;
                                cx.notify();
                            })),
                    )
                    .child(
                        NavItem::new(a, "nav-connection", "Server & UI")
                            .active(self.page == Page::Connection)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.page = Page::Connection;
                                cx.notify();
                            })),
                    ),
            )
            .child(Divider::new(a, "sidebar-divider-top"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(Eyebrow::new(a, "New Thread"))
                    .child(a.field("new-session-dir", &self.new_session_dir_input, "Directory"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div().flex_1().child(
                                    Button::new(a, "btn-new-session", "+ Session")
                                        .variant(ButtonVariant::Primary)
                                        .size(ControlSize::Sm)
                                        .block(true)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.create_new_session(None, window, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().flex_1().child(
                                    Button::new(a, "btn-new-review", "PR Review")
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .block(true)
                                        .on_click(cx.listener(|app, _, window, cx| {
                                            app.create_new_session(Some("review"), window, cx);
                                        })),
                                ),
                            ),
                    ),
            )
            .child(Divider::new(a, "sidebar-divider-sessions"))
            .child(sessions_list)
            .into_any_element()
    }

    fn render_threads_page(
        &self,
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let p = a.palette();

        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));

        let Some(session) = current else {
            return div()
                .flex_1()
                .min_h_0()
                .p(s.inset_lg())
                .flex()
                .items_center()
                .justify_center()
                .child(
                    EmptyState::new(a, "no-session-selected", "No session selected").description(
                        "Create a new session or PR Review from the sidebar, or start `redcode serve --service`.",
                    ),
                )
                .into_any_element();
        };

        let title = session_display_title(session);
        let dir = session.location.directory.clone();
        let agent_label = session.agent.clone().unwrap_or_else(|| "build".into());
        let diff_count = self.active_session.diffs.len();
        let term_count = self.active_session.terminals.len();

        // Header bar with Timeline / Changes tabs + Stop
        let header = div()
            .flex_none()
            .px(s.inset_md())
            .py(s.inset_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .bg(p.raised.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(s.gap_md())
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(Heading::new(a, title))
                            .child(Badge::new(a, "session-agent", agent_label)),
                    )
                    .child(Text::new(a, dir).role(TextRole::Code).muted(true)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "tab-timeline", "Timeline")
                            .variant(if self.thread_tab == ThreadTab::Timeline {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.thread_tab = ThreadTab::Timeline;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(
                            a,
                            "tab-changes",
                            if diff_count > 0 {
                                format!("Changes ({diff_count})")
                            } else {
                                "Changes".into()
                            },
                        )
                        .variant(if self.thread_tab == ThreadTab::Changes {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.thread_tab = ThreadTab::Changes;
                            cx.notify();
                        })),
                    )
                    .child(
                        Button::new(
                            a,
                            "tab-terminal",
                            if term_count > 0 {
                                format!("Terminal ({term_count})")
                            } else {
                                "Terminal".into()
                            },
                        )
                        .variant(if self.thread_tab == ThreadTab::Terminal {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.thread_tab = ThreadTab::Terminal;
                            cx.notify();
                        })),
                    )
                    .child(
                        Button::new(a, "btn-interrupt", "Stop")
                            .variant(ButtonVariant::Secondary)
                            .tone(Tone::Danger)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.interrupt_active_session(window, cx);
                            })),
                    ),
            );

        let body = match self.thread_tab {
            ThreadTab::Timeline => self.render_timeline_body(a),
            ThreadTab::Changes => self.render_changes_body(a),
            ThreadTab::Terminal => self.render_terminal_body(a, cx),
        };

        let dock = self.render_interaction_dock(a, cx);

        let composer = div()
            .flex_none()
            .p(s.inset_md())
            .border_t_1()
            .border_color(p.border.gpui())
            .bg(p.raised.gpui())
            .flex()
            .items_center()
            .gap(s.gap_sm())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(a.field("prompt-composer", &self.composer_input, "Prompt")),
            )
            .child(
                Button::new(
                    a,
                    "btn-send-prompt",
                    if self.active_session.sending {
                        "Sending…"
                    } else {
                        "Send"
                    },
                )
                .variant(ButtonVariant::Primary)
                .size(ControlSize::Md)
                .disabled(self.active_session.sending)
                .on_click(cx.listener(|app, _, window, cx| {
                    app.send_prompt(window, cx);
                })),
            );

        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .child(dock)
            .child(composer)
            .into_any_element()
    }

    fn render_timeline_body(&self, a: &reddb_design_system_gpui::Appearance) -> AnyElement {
        let s = a.spatial();
        let p = a.palette();
        let mut timeline = div()
            .id("thread-timeline-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_sm());

        if self.active_session.loading && self.active_session.messages.is_empty() {
            timeline = timeline.child(
                Text::new(a, "Loading thread history…")
                    .role(TextRole::Body)
                    .muted(true),
            );
        } else if self.active_session.messages.is_empty() {
            timeline = timeline.child(
                EmptyState::new(a, "empty-thread", "Start the conversation")
                    .description("Send a prompt below with Ctrl+Enter."),
            );
        } else {
            for (idx, msg) in self.active_session.messages.iter().enumerate() {
                match msg {
                    SessionMessage::User { id, text } => {
                        timeline = timeline.child(
                            ChatMessage::new(
                                a,
                                SharedString::from(format!("u-{id}")),
                                "You",
                                text.clone(),
                            )
                            .is_user(true),
                        );
                    }
                    SessionMessage::Assistant { id, agent, content } => {
                        let author = agent.clone().unwrap_or_else(|| "Assistant".into());
                        let mut text_parts = Vec::new();
                        let mut tools = Vec::new();
                        for block in content {
                            match block {
                                AssistantContent::Text { text } if !text.trim().is_empty() => {
                                    text_parts.push(text.as_str());
                                }
                                AssistantContent::Tool {
                                    id: tid,
                                    name,
                                    ..
                                } => {
                                    let status = block.tool_status().unwrap_or("running");
                                    tools.push((tid.clone(), name.clone(), status.to_owned()));
                                }
                                _ => {}
                            }
                        }
                        if !text_parts.is_empty() {
                            let combined = text_parts.join("\n\n");
                            let initials: String = author
                                .split_whitespace()
                                .filter_map(|w| w.chars().next())
                                .take(2)
                                .collect::<String>()
                                .to_uppercase();
                            let fallback = if initials.is_empty() {
                                "AI".into()
                            } else {
                                initials
                            };
                            timeline = timeline.child(
                                div()
                                    .w_full()
                                    .p(s.inset_md())
                                    .rounded(a.panel_radius())
                                    .border_1()
                                    .border_color(p.border.gpui())
                                    .bg(p.sunken.gpui())
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap(s.gap_sm())
                                    .child(Avatar::new(
                                        a,
                                        SharedString::from(format!("av-{id}")),
                                        author.clone(),
                                        fallback,
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(s.gap_sm())
                                            .child(
                                                Text::new(a, author)
                                                    .role(TextRole::Caption)
                                                    .medium(true),
                                            )
                                            .child(render_markdown_body(a, id, &combined)),
                                    ),
                            );
                        }
                        for (tid, name, status) in tools {
                            let tone = match status.as_str() {
                                "completed" => Tone::Success,
                                "error" => Tone::Danger,
                                _ => Tone::Info,
                            };
                            timeline = timeline.child(
                                ToolActivity::new(a, format!("{name} ({tid})"), status).tone(tone),
                            );
                        }
                    }
                    SessionMessage::Shell {
                        id: _,
                        command,
                        status,
                    } => {
                        timeline = timeline.child(
                            ToolActivity::new(
                                a,
                                format!("$ {command}"),
                                status.clone().unwrap_or_else(|| "done".into()),
                            )
                            .tone(Tone::Neutral),
                        );
                    }
                    SessionMessage::System {
                        id,
                        text,
                        description,
                    }
                    | SessionMessage::Synthetic {
                        id,
                        text,
                        description,
                    } => {
                        let summary = description.clone().unwrap_or_else(|| text.clone());
                        timeline = timeline.child(
                            Card::new(a)
                                .id(SharedString::from(format!("sys-{id}-{idx}")))
                                .child(Text::new(a, summary).role(TextRole::Caption).muted(true)),
                        );
                    }
                    SessionMessage::Other => {}
                }
            }
        }

        timeline.into_any_element()
    }

    fn render_changes_body(&self, a: &reddb_design_system_gpui::Appearance) -> AnyElement {
        let s = a.spatial();
        let mut list = div()
            .id("thread-changes-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        if self.active_session.diffs.is_empty() {
            return list
                .child(
                    EmptyState::new(a, "no-session-diffs", "No file changes in this session yet")
                        .description(
                            "Modified files captured by Redcode session snapshots will appear here as native unified diffs.",
                        ),
                )
                .into_any_element();
        }

        for (idx, file_diff) in self.active_session.diffs.iter().enumerate() {
            let tone = match file_diff.status.as_str() {
                "added" => Tone::Success,
                "deleted" => Tone::Danger,
                _ => Tone::Info,
            };
            let (lines, truncated) = parse_unified_patch(&file_diff.patch, 140);
            let mut card = Card::new(a)
                .id(SharedString::from(format!("diff-card-{idx}")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(s.gap_sm())
                                .child(Pill::new(a, file_diff.status.clone()).tone(tone))
                                .child(Text::new(a, file_diff.file.clone()).role(TextRole::Code)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    Pill::new(a, format!("+{}", file_diff.additions))
                                        .tone(Tone::Success),
                                )
                                .child(
                                    Pill::new(a, format!("-{}", file_diff.deletions))
                                        .tone(Tone::Danger),
                                ),
                        ),
                )
                .child(Diff::new(a, lines));

            if truncated {
                card = card.child(
                    Text::new(a, "Diff truncated to first 140 lines for smooth scrolling.")
                        .role(TextRole::Caption)
                        .muted(true),
                );
            }
            list = list.child(card);
        }

        list.into_any_element()
    }

    fn render_terminal_body(
        &self,
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut list = div()
            .id("thread-terminal-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "terminal-command-input",
                        &self.terminal_cmd_input,
                        "Shell command",
                    )))
                    .child(
                        Button::new(a, "btn-run-terminal", "Run")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Md)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.run_terminal_command(window, cx);
                            })),
                    ),
            );

        if self.active_session.terminals.is_empty() {
            list = list.child(
                EmptyState::new(a, "no-terminals", "Run shell commands on the server")
                    .description(
                        "Commands run via Redcode's durable `/api/shell` API in this session's project directory — works for both local and remote daemons.",
                    ),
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
                            .gap(s.gap_sm())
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

    fn render_interaction_dock(
        &self,
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut dock = div()
            .flex_none()
            .px(s.inset_md())
            .pb(if self.active_session.permissions.is_empty() && self.active_session.forms.is_empty() {
                px(0.)
            } else {
                s.gap_sm()
            })
            .flex()
            .flex_col()
            .gap(s.gap_sm());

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
        a: &reddb_design_system_gpui::Appearance,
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
        a: &reddb_design_system_gpui::Appearance,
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
                        .child(Text::new(a, field.label().to_owned()).role(TextRole::Body).medium(true));
                    if let Some(desc) = description {
                        col = col.child(Text::new(a, desc.clone()).role(TextRole::Caption).muted(true));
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
                        .child(Text::new(a, field.label().to_owned()).role(TextRole::Body).medium(true));
                    if let Some(desc) = description {
                        col = col.child(Text::new(a, desc.clone()).role(TextRole::Caption).muted(true));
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
                        .child(Text::new(a, field.label().to_owned()).role(TextRole::Body).medium(true));
                    if let Some(desc) = description {
                        col = col.child(Text::new(a, desc.clone()).role(TextRole::Caption).muted(true));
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
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("workers-page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_lg())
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
                        .child(Heading::new(a, "Workers & Kubernetes Reverse Tunnels"))
                        .child(
                            Text::new(
                                a,
                                "Concurrent slot-level pool supporting local, direct HTTP, and outbound NAT/K8s reverse tunnels.",
                            )
                            .role(TextRole::Caption)
                            .muted(true),
                        ),
                )
                .child(
                    Button::new(a, "workers-refresh", "Refresh Pool")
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
                        Pill::new(a, format!("{} active batches", snapshot.batches.len()))
                            .tone(Tone::Neutral),
                    ),
            );

            if snapshot.workers.is_empty() {
                root = root.child(
                    EmptyState::new(a, "no-workers", "No workers registered").description(
                        "Generate a reverse-tunnel invitation below to connect a Raspberry Pi or Kubernetes pod.",
                    ),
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
                                            div()
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    Text::new(a, status.worker.id().to_owned())
                                                        .role(TextRole::Body)
                                                        .medium(true),
                                                )
                                                .child(
                                                    Text::new(a, status.worker.display_address())
                                                        .role(TextRole::Code)
                                                        .muted(true),
                                                ),
                                        ),
                                )
                                .child(badges),
                        ),
                    );
                }
            }

            if !snapshot.batches.is_empty() {
                root = root.child(Eyebrow::new(a, "Concurrent Worker Batches"));
                for batch in &snapshot.batches {
                    let tone = if batch.error.is_some() {
                        Tone::Danger
                    } else if batch.observing {
                        Tone::Info
                    } else {
                        Tone::Success
                    };
                    root = root.child(
                        ToolActivity::new(
                            a,
                            format!("Batch {} ({})", batch.id, batch.created_at),
                            batch
                                .error
                                .clone()
                                .unwrap_or_else(|| {
                                    if batch.observing {
                                        "running".into()
                                    } else {
                                        "completed".into()
                                    }
                                }),
                        )
                        .tone(tone),
                    );
                }
            }
        } else {
            root = root.child(
                Text::new(a, "Connect to a Redcode server to inspect workers.")
                    .role(TextRole::Body)
                    .muted(true),
            );
        }

        // Reverse-tunnel invitation card
        let mut invite_card = Card::new(a)
            .title("Invite K8s / NAT Worker (Reverse Tunnel)")
            .description("Generates a one-time enrollment code so a worker behind NAT or inside a Raspberry Pi K8s cluster can dial out to this server.")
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
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("harnesses-page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_lg())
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
                        .child(Heading::new(a, "External Harnesses (Claude · Codex · ACP)"))
                        .child(
                            Text::new(
                                a,
                                "Inspect installed external agent runtimes and active delegated runs.",
                            )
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
                                    .child(StatusIndicator::new(a, label.clone()).tone(tone))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                Text::new(a, label)
                                                    .role(TextRole::Body)
                                                    .medium(true),
                                            )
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

            if !snapshot.runs.is_empty() {
                root = root.child(Eyebrow::new(a, "Active Delegated Runs"));
                for run in &snapshot.runs {
                    root = root.child(
                        ToolActivity::new(
                            a,
                            format!(
                                "[{}] {} ({})",
                                harness_driver_label(run.driver),
                                run.directory,
                                run.id
                            ),
                            run.state.clone(),
                        )
                        .tone(Tone::Info),
                    );
                }
            }
        } else {
            root = root.child(
                Text::new(a, "Connect to a Redcode server to inspect harnesses.")
                    .role(TextRole::Body)
                    .muted(true),
            );
        }

        root.into_any_element()
    }

    fn render_connection_page(
        &self,
        a: &reddb_design_system_gpui::Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();

        let mut props = PropertyPanel::new(a)
            .title("Active Daemon Connection")
            .property("Endpoint", self.client.endpoint().url.clone())
            .property(
                "SSE Event Stream",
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

        let appearance_card = Card::new(a)
            .title("Appearance · @reddb-io/design-system v2026.12.22")
            .description("Live global Density and Motion axes backed by the unified Token IR.")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s.gap_sm())
                    .child(Eyebrow::new(a, "Density"))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .children(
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
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(6.))
                            .children(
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
            );

        div()
            .id("connection-page-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_lg())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "Server & Appearance"))
            .child(props)
            .child(
                Card::new(a)
                    .title("Connect to Local or Remote Redcode Daemon")
                    .description("Point this native GPUI client at localhost:35555 or any remote Redcode server over LAN/VPN.")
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
                                            "Discover Local (:35555)",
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
                                                "Starting Daemon…"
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
            .child(appearance_card)
            .into_any_element()
    }
}
