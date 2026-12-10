//! M3 + M4 — Right-hand Workbench hosting all 18 built-in RedCode GUI extensions
//! using 100% canonical `@reddb-io/design-system` GPUI components and tokens.

use crate::app::RedcodeDesktop;
use crate::daemon::format_terminal_lines;
use crate::diff::parse_unified_patch;
use crate::state::{
    InspectorTab, compute_context_breakdown, compute_context_percent, directory_basename,
    session_display_title, truncate_chars,
};
use reddb_design_system_gpui::{
    Appearance, ButtonStyle, ControlSize, TextRole,
    app::{Diff, PropertyPanel, UsageMeter},
    base::{
        Badge, Button, ButtonVariant, Card, CodeBlock, DropdownMenu, EmptyState, Eyebrow, Heading,
        MenuAction, StatusIndicator, Text, Tone,
    },
    data::TerminalSession,
    gpui::{prelude::FluentBuilder as _, *},
};

impl RedcodeDesktop {
    pub fn render_workbench_pane(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let weak = cx.entity().downgrade();
        let add_actions: Vec<MenuAction> = InspectorTab::ALL
            .iter()
            .filter(|tab| !self.disabled_extensions.contains(tab.id()))
            .map(|&tab| {
                let w = weak.clone();
                let open_mark = if self.open_inspector_tabs.contains(&tab) {
                    "✓ "
                } else {
                    ""
                };
                MenuAction::new(format!("{open_mark}{}", tab.label()), move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.open_inspector_ext(tab, window, cx);
                    });
                })
            })
            .collect();

        let mut tab_bar = div()
            .flex_none()
            .px(s.inset_sm())
            .py(px(6.))
            .border_b_1()
            .border_color(p.border.gpui())
            .bg(p.canvas.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(4.));

        let mut tabs_row = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.));

        for &tab in &self.open_inspector_tabs {
            let selected = self.inspector_tab == tab;
            let label = if tab == InspectorTab::Review && !self.active_session.diffs.is_empty() {
                format!("Review ({})", self.active_session.diffs.len())
            } else if tab == InspectorTab::Debug && !self.sse_debug_log.is_empty() {
                format!("Debug ({})", self.sse_debug_log.len())
            } else {
                tab.label().to_owned()
            };
            tabs_row = tabs_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        a.button(
                            SharedString::from(format!("wb-tab-{}", tab.id())),
                            label,
                            ButtonStyle::Segment { selected },
                            None,
                        )
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.open_inspector_ext(tab, window, cx);
                        })),
                    )
                    .when(self.open_inspector_tabs.len() > 1 && selected, |row| {
                        row.child(
                            Button::new(
                                a,
                                SharedString::from(format!("wb-close-{}", tab.id())),
                                "×",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.close_inspector_ext(tab, cx);
                            })),
                        )
                    }),
            );
        }

        tab_bar = tab_bar
            .child(tabs_row)
            .child(DropdownMenu::new(a, "wb-add-ext", "+ Ext", add_actions));

        let body = match self.inspector_tab {
            InspectorTab::Review => self.render_ext_review(a, cx),
            InspectorTab::Terminal => self.render_ext_terminal(a, cx),
            InspectorTab::File => self.render_ext_file(a, cx),
            InspectorTab::Context => self.render_ext_context(a, cx),
            InspectorTab::Details => self.render_ext_details(a, cx),
            InspectorTab::Execution => self.render_ext_execution(a, cx),
            InspectorTab::Delivery => self.render_ext_delivery(a, cx),
            InspectorTab::Btw => self.render_ext_btw(a, cx),
            InspectorTab::Debug => self.render_ext_debug(a, cx),
            InspectorTab::Creator => self.render_ext_creator(a, cx),
            InspectorTab::Design => self.render_ext_design(a, cx),
            InspectorTab::Browser => self.render_ext_browser(a, cx),
            InspectorTab::Pairing => self.render_ext_pairing(a, cx),
            InspectorTab::Import => self.render_ext_import(a, cx),
            InspectorTab::Ssh => self.render_ext_ssh(a, cx),
            InspectorTab::Wsl => self.render_ext_wsl(a, cx),
            InspectorTab::Updater => self.render_ext_updater(a),
            InspectorTab::Office => self.render_ext_office(a, cx),
        };

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.sunken.gpui())
            .flex()
            .flex_col()
            .child(tab_bar)
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .into_any_element()
    }

    // ---------- 1. review (Diff + file tree + inline review comments -> composer) ----------
    fn render_ext_review(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let mut root = div()
            .id("ext-review-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        if self.active_session.diffs.is_empty() {
            return root
                .child(
                    EmptyState::new(a, "ext-review-empty", "No file changes in this session")
                        .description(
                            "Modified files from Redcode snapshots appear here with inline review comments.",
                        ),
                )
                .into_any_element();
        }

        // File picker chips
        let selected_file = self
            .active_session
            .selected_diff_file
            .clone()
            .or_else(|| self.active_session.diffs.first().map(|d| d.file.clone()));

        let mut file_chips = div().flex().flex_wrap().gap(px(4.));
        for (idx, d) in self.active_session.diffs.iter().enumerate() {
            let f = d.file.clone();
            let is_sel = selected_file.as_deref() == Some(f.as_str());
            file_chips = file_chips.child(
                a.button(
                    SharedString::from(format!("diff-file-chip-{idx}")),
                    format!(
                        "{} (+{} -{})",
                        directory_basename(&d.file),
                        d.additions,
                        d.deletions
                    ),
                    ButtonStyle::Segment { selected: is_sel },
                    None,
                )
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.active_session.selected_diff_file = Some(f.clone());
                    cx.notify();
                })),
            );
        }
        root = root.child(file_chips);

        // Inline review comment input -> Composer
        if let Some(target_file) = selected_file.clone() {
            let f_add = target_file.clone();
            root = root.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                "review-comment-input",
                                &self.review_comment_input,
                                "Review comment",
                            )))
                            .child(
                                Button::new(a, "btn-add-review-comment", "Comment")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.add_review_comment(f_add.clone(), window, cx);
                                    })),
                            ),
                    )
                    .when(!self.active_session.review_comments.is_empty(), |card| {
                        let mut col = div()
                            .pt(s.gap_sm())
                            .flex()
                            .flex_col()
                            .gap(px(4.));
                        for c in &self.active_session.review_comments {
                            col = col.child(
                                Text::new(a, format!("• {}: {}", c.file, c.body))
                                    .role(TextRole::Caption),
                            );
                        }
                        col = col.child(
                            Button::new(
                                a,
                                "btn-send-review-comments",
                                format!(
                                    "Send {} comment(s) to Composer",
                                    self.active_session.review_comments.len()
                                ),
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.send_review_comments_to_composer(window, cx);
                            })),
                        );
                        card.child(col)
                    }),
            );
        }

        // Diff cards
        for (idx, diff) in self.active_session.diffs.iter().enumerate() {
            if let Some(ref sel) = selected_file
                && &diff.file != sel
            {
                continue;
            }
            let (lines, _truncated) = parse_unified_patch(&diff.patch, 220);
            let widget = Diff::new(a, lines);
            root = root.child(
                div()
                    .id(SharedString::from(format!("diff-view-{idx}")))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Text::new(a, diff.file.clone()).role(TextRole::Code))
                            .child(
                                Text::new(a, format!("+{} -{}", diff.additions, diff.deletions))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    )
                    .child(
                        div()
                            .rounded(a.radius())
                            .border_1()
                            .border_color(p.border.gpui())
                            .overflow_hidden()
                            .child(widget),
                    ),
            );
        }

        root.into_any_element()
    }

    // ---------- 2. terminal (Multi-tab interactive WebSocket PTY + Shell fallback) ----------
    fn render_ext_terminal(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("ext-terminal-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        // Interactive WebSocket PTY tabs bar
        let mut pty_bar = div()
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
                    .gap(px(4.))
                    .child(Eyebrow::new(a, "Interactive PTY (WebSocket)"))
                    .child(
                        Button::new(a, "btn-new-pty", "+ New PTY")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.create_and_connect_pty(window, cx);
                            })),
                    ),
            );

        let mut pty_tabs = div().flex().flex_wrap().gap(px(4.));
        for pty in &self.active_session.ptys {
            let id = pty.info.id.clone();
            let id_close = id.clone();
            let active = self.active_session.active_pty_id.as_deref() == Some(id.as_str());
            let title = format!(
                "{}{}",
                if pty.connected { "● " } else { "○ " },
                pty.info
                    .title
                    .clone()
                    .unwrap_or_else(|| truncate_chars(&pty.info.id, 12))
            );
            pty_tabs = pty_tabs.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        a.button(
                            SharedString::from(format!("pty-tab-{id}")),
                            title,
                            ButtonStyle::Segment { selected: active },
                            None,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.active_session.active_pty_id = Some(id.clone());
                            cx.notify();
                        })),
                    )
                    .child(
                        Button::new(a, SharedString::from(format!("pty-close-{id_close}")), "×")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.close_pty_tab(id_close.clone(), window, cx);
                            })),
                    ),
            );
        }
        pty_bar = pty_bar.child(pty_tabs);
        root = root.child(pty_bar);

        if let Some(active_pty) = self
            .active_session
            .active_pty_id
            .as_deref()
            .and_then(|id| self.active_session.ptys.iter().find(|p| p.info.id == id))
            .or_else(|| self.active_session.ptys.first())
        {
            let lines: Vec<SharedString> = format_terminal_lines(&active_pty.output, 160)
                .into_iter()
                .map(SharedString::from)
                .collect();
            let title = active_pty
                .info
                .title
                .clone()
                .unwrap_or_else(|| active_pty.info.id.clone());
            let session_view = TerminalSession::new(a, "pty-live-output", title, lines);
            root = root.child(session_view).child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "pty-stdin-input",
                        &self.pty_input,
                        "PTY stdin",
                    )))
                    .child(
                        Button::new(a, "btn-pty-send", "Send ↵")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.send_active_pty_line(window, cx);
                            })),
                    ),
            );
        }

        // Quick one-shot daemon shell runner (`/api/shell`)
        root = root.child(
            Card::new(a)
                .child(Eyebrow::new(a, "Quick Shell Command (/api/shell)"))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(div().flex_1().min_w_0().child(a.field(
                            "terminal-cmd-input",
                            &self.terminal_cmd_input,
                            "Shell command",
                        )))
                        .child(
                            Button::new(a, "btn-run-shell", "Run")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.run_terminal_command(window, cx);
                                })),
                        ),
                ),
        );

        for (idx, term) in self.active_session.terminals.iter().enumerate() {
            let lines: Vec<SharedString> = format_terminal_lines(&term.output, 120)
                .into_iter()
                .map(SharedString::from)
                .collect();
            let view = TerminalSession::new(
                a,
                SharedString::from(format!("shell-term-{idx}")),
                format!("{} ({})", term.command, term.status),
                lines,
            );
            let tid = term.id.clone();
            let running = term.status == "running";
            root = root.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(view)
                    .when(running, |c| {
                        c.child(
                            div().flex().justify_end().child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("kill-shell-{idx}")),
                                    "Kill Process",
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.kill_terminal(tid.clone(), window, cx);
                                })),
                            ),
                        )
                    }),
            );
        }

        root.into_any_element()
    }

    // ---------- 3. file (/api/fs tree & file viewer) ----------
    fn render_ext_file(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let current_path = self.active_session.fs_path.clone();

        let mut root = div()
            .id("ext-file-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        Text::new(
                            a,
                            if current_path.is_empty() {
                                "/ (workspace root)".to_owned()
                            } else {
                                format!("/{current_path}")
                            },
                        )
                        .role(TextRole::Code),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .when(!current_path.is_empty(), |r| {
                                let parent = current_path
                                    .rsplit_once(['/', '\\'])
                                    .map(|(head, _)| head.to_owned())
                                    .unwrap_or_default();
                                r.child(
                                    Button::new(a, "fs-up", ".. Up")
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.open_fs_directory(parent.clone(), window, cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new(a, "fs-refresh", "Refresh")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.load_inspector_tab_data(
                                            InspectorTab::File,
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    ),
            );

        if self.active_session.fs_entries.is_empty() {
            root = root.child(
                EmptyState::new(a, "fs-empty", "No files loaded")
                    .description("Click Refresh to list project files via /api/fs/list."),
            );
        } else {
            let mut list = div()
                .rounded(a.radius())
                .border_1()
                .border_color(p.border.gpui())
                .bg(p.canvas.gpui())
                .p(px(6.))
                .flex()
                .flex_col()
                .gap(px(2.));

            for (idx, entry) in self.active_session.fs_entries.iter().take(120).enumerate() {
                let is_dir = entry.is_dir();
                let target = entry.path.clone();
                let selected = self.active_session.fs_selected_file.as_deref()
                    == Some(entry.path.as_str());
                let prefix = if is_dir { "📁 " } else { "📄 " };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("fs-entry-{idx}")))
                        .px(px(6.))
                        .py(px(4.))
                        .rounded(a.radius())
                        .bg(if selected {
                            p.selected.gpui()
                        } else {
                            transparent_black()
                        })
                        .hover(|st| st.bg(p.hover.gpui()))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_between()
                        .on_click(cx.listener(move |app, _, window, cx| {
                            if is_dir {
                                app.open_fs_directory(target.clone(), window, cx);
                            } else {
                                app.open_fs_file(target.clone(), window, cx);
                            }
                        }))
                        .child(
                            Text::new(a, format!("{prefix}{}", entry.name))
                                .role(TextRole::Caption)
                                .medium(is_dir || selected),
                        )
                        .when_some(entry.size, |r, sz| {
                            r.child(
                                Text::new(a, format!("{sz} B"))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            )
                        }),
                );
            }
            root = root.child(list);
        }

        if let (Some(path), Some(content)) = (
            self.active_session.fs_selected_file.as_ref(),
            self.active_session.fs_file_content.as_ref(),
        ) {
            root = root
                .child(Eyebrow::new(a, path.clone()))
                .child(CodeBlock::new(a, "fs-code-preview", content.clone()));
        }

        root.into_any_element()
    }

    // ---------- 4. context (Token breakdown + UsageMeter + Compaction) ----------
    fn render_ext_context(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));
        let pct = current.and_then(|ses| compute_context_percent(ses, &self.models));
        let used_tokens = current
            .and_then(|ses| ses.tokens.as_ref())
            .map(|t| t.total())
            .unwrap_or(0.0);
        let source_msgs = if self.active_session.context_messages.is_empty() {
            &self.active_session.messages
        } else {
            &self.active_session.context_messages
        };
        let bd = compute_context_breakdown(source_msgs);

        let mut props = PropertyPanel::new(a)
            .title("Context Breakdown")
            .property("Active messages", bd.total_messages.to_string())
            .property("User text (chars)", bd.user_chars.to_string())
            .property("Assistant text (chars)", bd.assistant_chars.to_string())
            .property("Tool payloads (chars)", bd.tool_chars.to_string())
            .property("System/Synthetic (chars)", bd.system_chars.to_string());
        if let Some(tokens) = current.and_then(|ses| ses.tokens.as_ref()) {
            props = props
                .property("Input tokens", format!("{:.0}", tokens.input))
                .property("Output tokens", format!("{:.0}", tokens.output))
                .property("Reasoning tokens", format!("{:.0}", tokens.reasoning))
                .property("Cache read tokens", format!("{:.0}", tokens.cache.read));
        }

        div()
            .id("ext-context-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(UsageMeter::new(
                a,
                "ctx-window-meter",
                format!(
                    "Context Window ({})",
                    pct.map(|p| format!("{p}%"))
                        .unwrap_or_else(|| "—".into())
                ),
                used_tokens.max(0.0),
                200_000.0,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-compact-context", "Compact Context (/compact)")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.compact_active_session(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-refresh-context", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_inspector_tab_data(InspectorTab::Context, window, cx);
                            })),
                    ),
            )
            .child(props)
            .into_any_element()
    }

    // ---------- 5. details (Session metadata, Artifacts, Export & Share) ----------
    fn render_ext_details(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));

        let mut root = div()
            .id("ext-details-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        if let Some(ses) = current {
            let model_str = ses
                .model
                .as_ref()
                .and_then(|m| m.model_id.clone())
                .unwrap_or_else(|| "default".into());
            let props = PropertyPanel::new(a)
                .title("Session Details")
                .property("ID", ses.id.clone())
                .property("Title", session_display_title(ses))
                .property("Directory", ses.location.directory.clone())
                .property("Agent", ses.agent.clone().unwrap_or_else(|| "build".into()))
                .property("Model", model_str)
                .property(
                    "Cost",
                    ses.cost
                        .map(|c| format!("${c:.4}"))
                        .unwrap_or_else(|| "$0.00".into()),
                )
                .property(
                    "Share URL",
                    ses.share
                        .as_ref()
                        .map(|sh| sh.url.clone())
                        .unwrap_or_else(|| "Not shared".into()),
                );
            root = root.child(props).child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-export-session", "Export JSON")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.export_active_session(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-share-session", "Share Link")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.share_active_session(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-copy-sid", "Copy ID")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.copy_active_session_id(cx);
                            })),
                    ),
            );
        }

        root = root.child(Eyebrow::new(a, "Published Artifacts (/artifact)"));
        if self.active_session.artifacts.is_empty() {
            root = root.child(
                Text::new(a, "No artifacts published in this session.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for art in &self.active_session.artifacts {
                root = root.child(
                    Card::new(a)
                        .child(
                            Text::new(
                                a,
                                art.title
                                    .clone()
                                    .or_else(|| art.name.clone())
                                    .unwrap_or_else(|| art.id.clone()),
                            )
                            .role(TextRole::Body)
                            .medium(true),
                        )
                        .when_some(art.path.clone(), |c, path| {
                            c.child(Text::new(a, path).role(TextRole::Code).muted(true))
                        }),
                );
            }
        }

        root.into_any_element()
    }

    // ---------- 6. execution (Execution graph, Subagents, Monitors) ----------
    fn render_ext_execution(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let active_sid = self.selected_session_id.as_deref();
        let child_sessions: Vec<_> = self
            .sessions
            .iter()
            .filter(|ses| ses.parent_id.is_some() && ses.parent_id.as_deref() == active_sid)
            .collect();

        let mut root = div()
            .id("ext-exec-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Eyebrow::new(a, "Subagents & Child Sessions"))
                    .child(
                        Button::new(a, "btn-refresh-exec", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_inspector_tab_data(
                                    InspectorTab::Execution,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            );

        if child_sessions.is_empty() {
            root = root.child(
                Text::new(a, "No subagent child sessions spawned from this thread yet.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for child in child_sessions {
                let cid = child.id.clone();
                let running = self.active_sessions.contains(&cid);
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(a, session_display_title(child))
                                            .role(TextRole::Body)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(
                                            a,
                                            child
                                                .agent
                                                .clone()
                                                .unwrap_or_else(|| "subagent".into()),
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(
                                        StatusIndicator::new(
                                            a,
                                            if running { "Running" } else { "Settled" },
                                        )
                                        .tone(if running { Tone::Success } else { Tone::Neutral }),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("open-child-{cid}")),
                                            "Open",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.select_session(cid.clone(), window, cx);
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }

        root = root.child(Eyebrow::new(a, "Active Monitors (/monitor)"));
        if self.active_session.monitors.is_empty() {
            root = root.child(
                Text::new(a, "No background monitors registered.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for (idx, m) in self.active_session.monitors.iter().enumerate() {
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Text::new(a, m.name.clone().unwrap_or_else(|| m.id.clone()))
                                    .role(TextRole::Body),
                            )
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("mon-{idx}")),
                                    m.status.clone().unwrap_or_else(|| "active".into()),
                                )
                                .tone(Tone::Info),
                            ),
                    ),
                );
            }
        }

        if let Some(ref graph) = self.active_session.execution_graph {
            let pretty = serde_json::to_string_pretty(graph).unwrap_or_default();
            root = root
                .child(Eyebrow::new(a, "Execution Graph Snapshot"))
                .child(CodeBlock::new(
                    a,
                    "exec-graph-json",
                    pretty.chars().take(4000).collect::<String>(),
                ));
        }

        root.into_any_element()
    }

    // ---------- 7. delivery (Git VCS, PR Review, Worktrees) ----------
    fn render_ext_delivery(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let vcs = self.active_session.vcs.as_ref();
        let props = PropertyPanel::new(a)
            .title("Git & Delivery Status")
            .property(
                "Branch",
                vcs.and_then(|v| v.branch.clone())
                    .unwrap_or_else(|| "—".into()),
            )
            .property(
                "Remote",
                vcs.and_then(|v| v.remote.clone())
                    .unwrap_or_else(|| "origin".into()),
            )
            .property(
                "Working tree",
                match vcs.and_then(|v| v.dirty) {
                    Some(true) => "Modified",
                    Some(false) => "Clean",
                    None => "Unknown",
                },
            )
            .property("Changed files", self.active_session.diffs.len().to_string())
            .property("Worktrees", self.worktrees.len().to_string());

        div()
            .id("ext-delivery-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(props)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-delivery-pr-review", "Run PR Review Agent")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.create_session_in(None, Some("review"), window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-delivery-refresh", "Refresh VCS")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_inspector_tab_data(InspectorTab::Delivery, window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    // ---------- 8. btw (Parallel /btw side-question scratchpad) ----------
    fn render_ext_btw(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("ext-btw-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "BTW Scratchpad").level(3))
            .child(
                Text::new(
                    a,
                    "Ask a parallel question using this session's context without mutating the main thread.",
                )
                .role(TextRole::Caption)
                .muted(true),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "btw-prompt-input",
                        &self.btw_input,
                        "Side question",
                    )))
                    .child(
                        Button::new(
                            a,
                            "btn-send-btw",
                            if self.active_session.btw_loading {
                                "Thinking…"
                            } else {
                                "Ask"
                            },
                        )
                        .variant(ButtonVariant::Primary)
                        .size(ControlSize::Sm)
                        .disabled(self.active_session.btw_loading)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.send_btw_prompt(window, cx);
                        })),
                    ),
            );

        for item in self.active_session.btw_history.iter().rev() {
            root = root.child(
                Card::new(a)
                    .child(
                        Text::new(a, format!("> {}", item.prompt))
                            .role(TextRole::Caption)
                            .medium(true),
                    )
                    .child(Text::new(a, item.reply.clone()).role(TextRole::Body)),
            );
        }

        root.into_any_element()
    }

    // ---------- 9. debug (Live SSE Event Log & JSON Inspector) ----------
    fn render_ext_debug(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("ext-debug-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Eyebrow::new(
                        a,
                        format!("SSE Event Stream ({} buffered)", self.sse_debug_log.len()),
                    ))
                    .child(
                        Button::new(a, "btn-clear-debug", "Clear")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.sse_debug_log.clear();
                                cx.notify();
                            })),
                    ),
            );

        if self.sse_debug_log.is_empty() {
            root = root.child(
                EmptyState::new(a, "debug-empty", "No SSE events captured yet")
                    .description("Live events from GET /api/event appear here in real time."),
            );
        } else {
            for entry in self.sse_debug_log.iter().rev().take(60) {
                let raw = entry.raw_json.clone();
                root = root.child(
                    Card::new(a)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("sse-ev-{}", entry.seq)),
                                        entry.event_type.clone(),
                                    )
                                    .tone(Tone::Info),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            Text::new(a, format!("#{}", entry.seq))
                                                .role(TextRole::Caption)
                                                .muted(true),
                                        )
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!(
                                                    "sse-copy-{}",
                                                    entry.seq
                                                )),
                                                "Copy JSON",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.copy_text(raw.clone(), "SSE JSON", cx);
                                            })),
                                        ),
                                ),
                        )
                        .child(
                            Text::new(a, entry.preview.clone())
                                .role(TextRole::Code)
                                .muted(true),
                        ),
                );
            }
        }

        root.into_any_element()
    }

    // ---------- 10. creator (Visual Components & Plugins) ----------
    fn render_ext_creator(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("ext-creator-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Heading::new(a, "Creator Components & Plugins").level(3))
                    .child(
                        Button::new(a, "btn-refresh-creator", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_inspector_tab_data(InspectorTab::Creator, window, cx);
                            })),
                    ),
            );

        root = root.child(Eyebrow::new(a, "Visual Components"));
        if self.active_session.creator_components.is_empty() {
            root = root.child(
                Text::new(
                    a,
                    "No components installed in this project. Ask Creator to build an interactive artifact.",
                )
                .role(TextRole::Caption)
                .muted(true),
            );
        } else {
            for comp in &self.active_session.creator_components {
                root = root.child(
                    Card::new(a)
                        .child(
                            Text::new(a, comp.name.clone().unwrap_or_else(|| comp.id.clone()))
                                .role(TextRole::Body)
                                .medium(true),
                        )
                        .when_some(comp.description.clone(), |c, d| {
                            c.child(Text::new(a, d).role(TextRole::Caption).muted(true))
                        }),
                );
            }
        }

        root = root.child(Eyebrow::new(a, "Project Plugins"));
        if self.active_session.creator_plugins.is_empty() {
            root = root.child(
                Text::new(a, "No Creator plugins installed.")
                    .role(TextRole::Caption)
                    .muted(true),
            );
        } else {
            for (idx, plug) in self.active_session.creator_plugins.iter().enumerate() {
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Text::new(a, plug.name.clone().unwrap_or_else(|| plug.id.clone()))
                                    .role(TextRole::Body),
                            )
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("cplug-{idx}")),
                                    plug.version.clone().unwrap_or_else(|| "installed".into()),
                                )
                                .tone(Tone::Success),
                            ),
                    ),
                );
            }
        }

        root.into_any_element()
    }

    // ---------- 11. design (Design Mode sessions & browser preview) ----------
    fn render_ext_design(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("ext-design-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Heading::new(a, "Design Mode").level(3))
                    .child(
                        Button::new(a, "btn-refresh-design", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_inspector_tab_data(InspectorTab::Design, window, cx);
                            })),
                    ),
            );

        if self.active_session.designs.is_empty() {
            root = root.child(
                EmptyState::new(a, "design-empty", "No Design revisions in this session")
                    .description("Switch agent to `design` to generate visual design revisions."),
            );
        } else {
            for (idx, d) in self.active_session.designs.iter().enumerate() {
                let url = d.url.clone();
                root = root.child(
                    Card::new(a)
                        .child(
                            Text::new(a, d.title.clone().unwrap_or_else(|| d.id.clone()))
                                .role(TextRole::Body)
                                .medium(true),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    Text::new(
                                        a,
                                        format!(
                                            "{} · {} revision(s)",
                                            d.status.as_deref().unwrap_or("active"),
                                            d.revision_count.unwrap_or(0)
                                        ),
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                )
                                .when_some(url, |row, u| {
                                    row.child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("design-open-{idx}")),
                                            "Open Preview",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(move |_, _, cx| {
                                            cx.open_url(&u);
                                        }),
                                    )
                                }),
                        ),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 12. browser ----------
    fn render_ext_browser(&self, a: &Appearance, _cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let url = self.client.endpoint().url.clone();
        div()
            .id("ext-browser-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "Browser Automation & Preview").level(3))
            .child(
                Card::new(a)
                    .child(
                        Text::new(
                            a,
                            "Open the RedCode web interface or live preview directly in your system browser.",
                        )
                        .role(TextRole::Body)
                        .muted(true),
                    )
                    .child(
                        Button::new(a, "btn-open-browser-ui", format!("Open {url}"))
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(move |_, _, cx| {
                                cx.open_url(&url);
                            }),
                    ),
            )
            .into_any_element()
    }

    // ---------- 13. pairing (Remote Access & Pairing Code) ----------
    fn render_ext_pairing(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let ra = self.active_session.remote_access.as_ref();
        let props = PropertyPanel::new(a)
            .title("Remote Access")
            .property(
                "Status",
                if ra.is_some_and(|r| r.enabled) {
                    "Enabled"
                } else {
                    "Local only"
                },
            )
            .property(
                "Public URL",
                ra.and_then(|r| r.url.clone())
                    .unwrap_or_else(|| self.client.endpoint().url.clone()),
            );

        let mut root = div()
            .id("ext-pairing-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(props)
            .child(
                Button::new(a, "btn-create-pair-code", "Generate Pairing Code (/api/pair)")
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.generate_pairing_code(window, cx);
                    })),
            );

        if let Some(ref code) = self.active_session.latest_pairing_code {
            let copy_code = code.clone();
            root = root.child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Active Pairing Code"))
                    .child(Text::new(a, code.clone()).role(TextRole::Code))
                    .child(
                        Button::new(a, "btn-copy-pair-code", "Copy Code")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_code.clone()));
                                app.status_banner = Some("Pairing code copied.".into());
                                cx.notify();
                            })),
                    ),
            );
        }
        root.into_any_element()
    }

    // ---------- 14. import (Claude Code / Codex / Cursor sessions) ----------
    fn render_ext_import(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .id("ext-import-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Heading::new(a, "Import Foreign Sessions").level(3))
                    .child(
                        Button::new(a, "btn-refresh-import", "Scan Sources")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_inspector_tab_data(InspectorTab::Import, window, cx);
                            })),
                    ),
            );

        if !self.active_session.foreign_sources.is_empty() {
            let mut srcs = div().flex().flex_wrap().gap(px(4.));
            for (idx, src) in self.active_session.foreign_sources.iter().enumerate() {
                srcs = srcs.child(
                    Badge::new(
                        a,
                        SharedString::from(format!("fsrc-{idx}")),
                        src.label.clone().unwrap_or_else(|| src.id.clone()),
                    )
                    .tone(if src.available {
                        Tone::Success
                    } else {
                        Tone::Neutral
                    }),
                );
            }
            root = root.child(srcs);
        }

        if self.active_session.foreign_sessions.is_empty() {
            root = root.child(
                EmptyState::new(a, "import-empty", "No foreign sessions scanned yet")
                    .description("Click Scan Sources to discover Claude Code, Codex, or Cursor sessions."),
            );
        } else {
            for (idx, fs) in self
                .active_session
                .foreign_sessions
                .iter()
                .take(25)
                .enumerate()
            {
                let src = fs.source.clone();
                let fid = fs.id.clone();
                root = root.child(
                    Card::new(a).child(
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
                                    .flex_col()
                                    .child(
                                        Text::new(
                                            a,
                                            fs.title.clone().unwrap_or_else(|| fs.id.clone()),
                                        )
                                        .role(TextRole::Caption)
                                        .medium(true),
                                    )
                                    .child(
                                        Text::new(a, fs.source.clone())
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("btn-import-fs-{idx}")),
                                    "Import",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.import_foreign_session(
                                        src.clone(),
                                        fid.clone(),
                                        window,
                                        cx,
                                    );
                                })),
                            ),
                    ),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 15. ssh ----------
    fn render_ext_ssh(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        div()
            .id("ext-ssh-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "SSH & Remote Tunnels").level(3))
            .child(
                Text::new(
                    a,
                    "Connect remote hosts over SSH port-forwarding or outbound reverse tunnels (K8s/NAT).",
                )
                .role(TextRole::Caption)
                .muted(true),
            )
            .child(CodeBlock::new(
                a,
                "ssh-tunnel-snippet",
                "ssh -L 35555:127.0.0.1:35555 user@remote-host\n# Then connect Redcode Desktop to http://127.0.0.1:35555",
            ))
            .child(
                Button::new(a, "btn-ssh-open-servers", "Manage Multi-Server Profiles")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.page = crate::state::Page::Connection;
                        app.select_settings_section(
                            crate::state::SettingsSection::Servers,
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element()
    }

    // ---------- 16. wsl ----------
    fn render_ext_wsl(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let active_dir = self.active_directory(cx);
        let wsl_equiv = if active_dir.len() > 2 && active_dir.as_bytes()[1] == b':' {
            let drive = (active_dir.as_bytes()[0] as char).to_lowercase();
            let rest = active_dir[2..].replace('\\', "/");
            format!("/mnt/{drive}{rest}")
        } else {
            active_dir.clone()
        };
        div()
            .id("ext-wsl-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "Windows WSL Bridge").level(3))
            .child(
                PropertyPanel::new(a)
                    .title("Active Workspace Path")
                    .property("Windows Path", active_dir)
                    .property("WSL Path", wsl_equiv),
            )
            .into_any_element()
    }

    // ---------- 17. updater ----------
    fn render_ext_updater(&self, a: &Appearance) -> AnyElement {
        let s = a.spatial();
        let daemon_ver = match &self.connection {
            crate::state::ConnectionState::Connected(info) => info.version.clone(),
            _ => "Disconnected".into(),
        };
        div()
            .id("ext-updater-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "Desktop Updater").level(3))
            .child(
                PropertyPanel::new(a)
                    .title("Build & Channel")
                    .property("Client", "redcode-desktop-gpui 0.1.0 (Rust / GPUI)")
                    .property("Design System", "@reddb-io/design-system v2026.12.22")
                    .property("Daemon Version", daemon_ver)
                    .property("Channel", "Local workspace build"),
            )
            .into_any_element()
    }

    // ---------- 18. microsoft-office ----------
    fn render_ext_office(&self, a: &Appearance, _cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let office_files: Vec<_> = self
            .project_files
            .iter()
            .filter(|f| {
                let lower = f.path.to_lowercase();
                lower.ends_with(".docx")
                    || lower.ends_with(".xlsx")
                    || lower.ends_with(".pptx")
                    || lower.ends_with(".csv")
            })
            .collect();

        let mut root = div()
            .id("ext-office-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "Office Documents").level(3));

        if office_files.is_empty() {
            root = root.child(
                EmptyState::new(a, "office-empty", "No Office documents detected")
                    .description("Workspace .docx, .xlsx, .pptx, and .csv files appear here."),
            );
        } else {
            for f in office_files.into_iter().take(20) {
                root = root.child(
                    Card::new(a).child(Text::new(a, f.path.clone()).role(TextRole::Code)),
                );
            }
        }
        root.into_any_element()
    }
}
