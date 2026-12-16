//! M3 + M4 — Right-hand Workbench hosting all 18 built-in RedCode GUI extensions
//! using 100% canonical `@reddb-io/design-system` GPUI components and tokens.

use crate::app::RedcodeDesktop;
use crate::daemon::format_terminal_lines;
use crate::engine::format_monitor_title;
use crate::icons::{RcIcon, icon_button, icon_button_with_count};
use crate::state::{
    InspectorTab, compute_context_breakdown, compute_context_percent, directory_basename,
    session_display_title, truncate_chars,
};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::PropertyPanel,
    base::{
        Badge, Button, ButtonVariant, Card, CardPadding, CodeBlock, EmptyState, Eyebrow, Heading,
        ExpandableToolbar, Meter, StatusIndicator, Text, Tone, ToolbarAction, ToolbarDirection, ToolbarMode,
    },
    data::{BreakdownBar, BreakdownItem, TerminalSession},
    gpui::{
        component::{
            Selectable as _, Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
        },
        prelude::FluentBuilder as _,
        *,
    },
};

const PRIMARY_RAIL_TABS: [InspectorTab; 10] = [
    InspectorTab::Review,
    InspectorTab::Terminal,
    InspectorTab::File,
    InspectorTab::Context,
    InspectorTab::Browser,
    InspectorTab::Delivery,
    InspectorTab::Execution,
    InspectorTab::Creator,
    InspectorTab::Btw,
    InspectorTab::Debug,
];

const SECONDARY_RAIL_TABS: [InspectorTab; 8] = [
    InspectorTab::Details,
    InspectorTab::Design,
    InspectorTab::Pairing,
    InspectorTab::Import,
    InspectorTab::Ssh,
    InspectorTab::Wsl,
    InspectorTab::Updater,
    InspectorTab::Office,
];

fn extension_icon(tab: InspectorTab) -> RcIcon {
    match tab {
        InspectorTab::Review => RcIcon::Review,
        InspectorTab::Terminal => RcIcon::Terminal,
        InspectorTab::File => RcIcon::FileTree,
        InspectorTab::Context => RcIcon::Layers,
        InspectorTab::Details => RcIcon::Sliders,
        InspectorTab::Execution => RcIcon::Activity,
        InspectorTab::Delivery => RcIcon::BranchOut,
        InspectorTab::Btw => RcIcon::Help,
        InspectorTab::Debug => RcIcon::Console,
        InspectorTab::Creator => RcIcon::Extensions,
        InspectorTab::Design => RcIcon::Models,
        InspectorTab::Browser => RcIcon::Globe,
        InspectorTab::Pairing => RcIcon::Lock,
        InspectorTab::Import => RcIcon::FolderAdd,
        InspectorTab::Ssh => RcIcon::Server,
        InspectorTab::Wsl => RcIcon::Cpu,
        InspectorTab::Updater => RcIcon::Refresh,
        InspectorTab::Office => RcIcon::Folder,
    }
}

fn extension_icon_for(tab: InspectorTab, active: bool) -> RcIcon {
    if active {
        match tab {
            InspectorTab::Review => RcIcon::ReviewActive,
            InspectorTab::Terminal => RcIcon::TerminalActive,
            InspectorTab::File => RcIcon::FileTreeActive,
            _ => extension_icon(tab),
        }
    } else {
        extension_icon(tab)
    }
}

fn extension_summary(tab: InspectorTab) -> &'static str {
    match tab {
        InspectorTab::Review => "Unified diffs, snapshots, and inline review comments",
        InspectorTab::Terminal => "Interactive PTY sessions and shell runner",
        InspectorTab::File => "Browse project files and preview source code",
        InspectorTab::Context => "Token usage, context window budget, and compaction",
        InspectorTab::Details => "Session metadata, artifacts, and model info",
        InspectorTab::Execution => "Live execution graph, subagents, and monitors",
        InspectorTab::Delivery => "Git branch status, worktrees, and PR review",
        InspectorTab::Btw => "Parallel side questions without mutating the thread",
        InspectorTab::Debug => "Live SSE event stream inspector and raw JSON",
        InspectorTab::Creator => "Visual components and project plugins",
        InspectorTab::Design => "Visual design revisions and live preview links",
        InspectorTab::Browser => "Web search and browser inspection tools",
        InspectorTab::Pairing => "Remote access pairing codes and mobile clients",
        InspectorTab::Import => "Import sessions from Claude Code, Codex, or Cursor",
        InspectorTab::Ssh => "Remote SSH host sessions and daemon forwarding",
        InspectorTab::Wsl => "Windows Subsystem for Linux workspace environments",
        InspectorTab::Updater => "Release channel and binary version status",
        InspectorTab::Office => "Microsoft Office document and spreadsheet tools",
    }
}

impl RedcodeDesktop {
    fn render_extension_body(
        &self,
        tab: InspectorTab,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            InspectorTab::Review => self.render_review_deep(a, cx),
            InspectorTab::Terminal => self.render_ext_terminal(a, cx),
            InspectorTab::File => self.render_ext_file(a, cx),
            InspectorTab::Context => self.render_ext_context(a, cx),
            InspectorTab::Details => self.render_details_deep(a, cx),
            InspectorTab::Execution => self.render_ext_execution(a, cx),
            InspectorTab::Delivery => self.render_delivery_deep(a, cx),
            InspectorTab::Btw => self.render_ext_btw(a, cx),
            InspectorTab::Debug => self.render_ext_debug(a, cx),
            InspectorTab::Creator => self.render_ext_creator(a, cx),
            InspectorTab::Design => self.render_ext_design(a, cx),
            InspectorTab::Browser => self.render_ext_browser(a, cx),
            InspectorTab::Pairing => self.render_ext_pairing(a, cx),
            InspectorTab::Import => self.render_ext_import(a, cx),
            InspectorTab::Ssh => self.render_ext_ssh(a, cx),
            InspectorTab::Wsl => self.render_ext_wsl(a, cx),
            InspectorTab::Updater => self.render_ext_updater(a, cx),
            InspectorTab::Office => self.render_ext_office(a, cx),
        }
    }

    fn extension_badge_count(&self, tab: InspectorTab) -> usize {
        match tab {
            InspectorTab::Review => self.active_session.diffs.len(),
            InspectorTab::Debug => self.sse_debug_log.len(),
            _ => 0,
        }
    }

    fn extension_tooltip(&self, tab: InspectorTab) -> SharedString {
        match tab {
            InspectorTab::Review => {
                let n = self.active_session.diffs.len();
                if n > 0 {
                    format!("Review ({n} {})", if n == 1 { "change" } else { "changes" }).into()
                } else {
                    "Review".into()
                }
            }
            InspectorTab::Debug => {
                let n = self.sse_debug_log.len();
                if n > 0 {
                    format!("Debug ({n} {})", if n == 1 { "event" } else { "events" }).into()
                } else {
                    "Debug".into()
                }
            }
            InspectorTab::Terminal => {
                let n = self.active_session.ptys.len();
                if n > 0 {
                    format!(
                        "Terminal ({n} {})",
                        if n == 1 { "session" } else { "sessions" }
                    )
                    .into()
                } else {
                    "Terminal".into()
                }
            }
            InspectorTab::Delivery => {
                "Delivery — Tasks, Artifacts, Skills, Monitors, Hooks, Automations".into()
            }
            InspectorTab::Execution => "Execution — Subagents, Workers, Execution".into(),
            InspectorTab::Creator => "Creator — Visual components & plugins".into(),
            InspectorTab::Btw => "BTW — Parallel side questions".into(),
            _ => tab.label().into(),
        }
    }

    fn render_workbench_icon_tab(
        &self,
        a: &Appearance,
        id: impl Into<ElementId>,
        tab: InspectorTab,
        selected: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let p = a.palette();
        let icon = extension_icon_for(tab, selected);
        let tooltip = self.extension_tooltip(tab);
        let count = self.extension_badge_count(tab);
        let btn = if count > 0 {
            icon_button_with_count(a, id, icon, tooltip, count, selected, on_click)
        } else {
            icon_button(a, id, icon, tooltip, selected, false, on_click)
        };
        div()
            .h_full()
            .flex()
            .items_center()
            .border_b_2()
            .border_color(if selected {
                p.primary.gpui()
            } else {
                transparent_black()
            })
            .child(btn)
            .into_any_element()
    }

    fn render_workbench_rail_item(
        &self,
        a: &Appearance,
        id: impl Into<ElementId>,
        tab: InspectorTab,
        selected: bool,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let p = a.palette();
        let icon = extension_icon_for(tab, selected);
        let tooltip = self.extension_tooltip(tab);
        let count = self.extension_badge_count(tab);
        let btn = if count > 0 {
            icon_button_with_count(a, id, icon, tooltip, count, selected, on_click)
        } else {
            icon_button(a, id, icon, tooltip, selected, false, on_click)
        };
        div()
            .w_full()
            .h(px(34.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .border_l_2()
            .border_color(if selected {
                p.primary.gpui()
            } else {
                transparent_black()
            })
            .child(btn)
            .into_any_element()
    }

    fn render_workbench_rail(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();

        let mut primary_col = div()
            .id("wb-rail-primary-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(2.));

        for tab in PRIMARY_RAIL_TABS {
            if self.disabled_extensions.contains(tab.id()) {
                continue;
            }
            let selected = !self.workbench_launcher_open && self.inspector_tab == tab;
            primary_col = primary_col.child(self.render_workbench_rail_item(
                a,
                SharedString::from(format!("wb-tab-{}", tab.id())),
                tab,
                selected,
                cx.listener(move |app, _, window, cx| {
                    app.open_inspector_ext(tab, window, cx);
                }),
            ));
        }

        // If a secondary extension is currently active, pin it directly in the rail with its active indicator.
        let active_secondary = (!self.workbench_launcher_open
            && SECONDARY_RAIL_TABS.contains(&self.inspector_tab)
            && !self.disabled_extensions.contains(self.inspector_tab.id()))
        .then_some(self.inspector_tab);

        if let Some(sec_tab) = active_secondary {
            primary_col = primary_col
                .child(div().w(px(20.)).h(px(1.)).my(px(4.)).bg(p.border.gpui()))
                .child(self.render_workbench_rail_item(
                    a,
                    SharedString::from(format!("wb-tab-{}", sec_tab.id())),
                    sec_tab,
                    true,
                    cx.listener(move |app, _, window, cx| {
                        app.open_inspector_ext(sec_tab, window, cx);
                    }),
                ));
        }

        let launcher_active = self.workbench_launcher_open;
        let bottom_col = div()
            .flex_none()
            .w_full()
            .pt(px(4.))
            .border_t_1()
            .border_color(p.border.gpui())
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_l_2()
                    .border_color(if launcher_active {
                        p.primary.gpui()
                    } else {
                        transparent_black()
                    })
                    .child(icon_button(
                        a,
                        "wb-add-ext",
                        RcIcon::Plus,
                        "More panels",
                        launcher_active,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.workbench_launcher_open = !app.workbench_launcher_open;
                            cx.notify();
                        }),
                    )),
            );

        div()
            .id("wb-icon-rail")
            .flex_none()
            .w(px(40.))
            .h_full()
            .bg(p.sunken.gpui())
            .border_l_1()
            .border_color(p.border.gpui())
            .py(px(6.))
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .gap(px(4.))
            .child(primary_col)
            .child(bottom_col)
            .into_any_element()
    }

    fn render_launcher_card(
        &self,
        a: &Appearance,
        tab: InspectorTab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let is_open = self.open_inspector_tabs.contains(&tab);
        let is_active = !self.workbench_launcher_open && self.inspector_tab == tab;
        let can_close =
            is_open && self.open_inspector_tabs.len() > 1 && tab != InspectorTab::Review;
        div()
            .w(px(196.))
            .min_w(px(168.))
            .child(
                Card::new(a)
                    .id(SharedString::from(format!("wb-launch-card-{}", tab.id())))
                    .padding(CardPadding::Sm)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .text_color(p.ink.gpui())
                                    .child(extension_icon(tab).render(px(14.)))
                                    .child(
                                        Text::new(a, tab.label())
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    ),
                            )
                            .when(is_open, |row| {
                                row.child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("wb-launch-open-{}", tab.id())),
                                        if is_active { "Active" } else { "Open" },
                                    )
                                    .tone(Tone::Success),
                                )
                            }),
                    )
                    .child(
                        Text::new(a, extension_summary(tab))
                            .role(TextRole::Caption)
                            .muted(true),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                div().flex_1().min_w_0().child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("wb-launch-{}", tab.id())),
                                        if is_open { "Focus" } else { "Open" },
                                    )
                                    .variant(if is_open {
                                        ButtonVariant::Ghost
                                    } else {
                                        ButtonVariant::Secondary
                                    })
                                    .size(ControlSize::Sm)
                                    .block(true)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.open_inspector_ext(tab, window, cx);
                                    })),
                                ),
                            )
                            .when(can_close, |row| {
                                row.child(icon_button(
                                    a,
                                    SharedString::from(format!("wb-launch-close-{}", tab.id())),
                                    RcIcon::Close,
                                    format!("Close {}", tab.label()),
                                    false,
                                    false,
                                    cx.listener(move |app, _, _, cx| {
                                        app.close_inspector_ext(tab, cx);
                                    }),
                                ))
                            }),
                    ),
            )
            .into_any_element()
    }

    fn render_workbench_launcher(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut secondary_grid = div().flex().flex_wrap().gap(s.gap_sm());
        for tab in SECONDARY_RAIL_TABS {
            if self.disabled_extensions.contains(tab.id()) {
                continue;
            }
            secondary_grid = secondary_grid.child(self.render_launcher_card(a, tab, cx));
        }

        let mut primary_grid = div().flex().flex_wrap().gap(s.gap_sm());
        for tab in PRIMARY_RAIL_TABS {
            if self.disabled_extensions.contains(tab.id()) {
                continue;
            }
            primary_grid = primary_grid.child(self.render_launcher_card(a, tab, cx));
        }

        div()
            .id("wb-launcher-scroll")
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
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(Heading::new(a, "More Panels").level(3))
                            .child(
                                Text::new(a, "Launch secondary extensions or jump to any workbench panel.")
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    )
                    .child(icon_button(
                        a,
                        "wb-launcher-close",
                        RcIcon::Close,
                        "Close panel launcher",
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.workbench_launcher_open = false;
                            cx.notify();
                        }),
                    )),
            )
            .child(Eyebrow::new(a, "Secondary Extensions"))
            .child(secondary_grid)
            .child(Eyebrow::new(a, "Primary Panels"))
            .child(primary_grid)
            .into_any_element()
    }

    fn render_workbench_bottom_split(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let quick_bottom_tabs = [
            InspectorTab::Terminal,
            InspectorTab::Review,
            InspectorTab::Execution,
            InspectorTab::Btw,
            InspectorTab::Debug,
        ];

        let mut bottom_tabs_row = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_hidden();

        for tab in quick_bottom_tabs {
            let sel = self.workbench_bottom_tab == tab;
            bottom_tabs_row = bottom_tabs_row.child(self.render_workbench_icon_tab(
                a,
                SharedString::from(format!("wb-bot-tab-{}", tab.id())),
                tab,
                sel,
                cx.listener(move |app, _, window, cx| {
                    app.workbench_bottom_tab = tab;
                    app.load_inspector_tab_data(tab, window, cx);
                    cx.notify();
                }),
            ));
        }

        let bottom_body = self.render_extension_body(self.workbench_bottom_tab, a, cx);
        div()
            .flex_1()
            .min_h(px(200.))
            .border_t_1()
            .border_color(p.border.gpui())
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .h(px(36.))
                    .px(s.inset_sm())
                    .border_b_1()
                    .border_color(p.border.gpui())
                    .bg(p.canvas.gpui())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(bottom_tabs_row)
                    .child(icon_button(
                        a,
                        "wb-bot-close",
                        RcIcon::Close,
                        "Close bottom split",
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.workbench_split_open = false;
                            cx.notify();
                        }),
                    )),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(bottom_body))
            .into_any_element()
    }

    pub fn render_workbench_pane(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let surface_a = a.with_control_size(ControlSize::Sm);
        let a = &surface_a;
        let p = a.palette();
        let s = a.spatial();

        let header_left = if self.workbench_launcher_open {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(p.ink.gpui())
                .child(RcIcon::GridPlus.render(px(14.)))
                .child(
                    Text::new(a, "More Panels")
                        .role(TextRole::Caption)
                        .medium(true),
                )
        } else {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_color(p.ink.gpui())
                .child(extension_icon_for(self.inspector_tab, true).render(px(14.)))
                .child(
                    Text::new(a, self.inspector_tab.label())
                        .role(TextRole::Caption)
                        .medium(true),
                )
        };

        let mut layout = vec![
            ToolbarAction::new(
                "wb-move-down",
                "Move to bottom split",
                RcIcon::ArrowDownToLine.render(px(15.)),
                cx.listener(|app, _, window, cx| {
                    app.move_active_workbench_tab_down(window, cx);
                }),
            ),
            ToolbarAction::new(
                "wb-split-bottom",
                "Toggle bottom split",
                RcIcon::LayoutBottom.render(px(15.)),
                cx.listener(|app, _, window, cx| {
                    app.toggle_workbench_split(window, cx);
                }),
            )
            .pressed(self.workbench_split_open),
        ];
        if !self.workbench_expanded {
            layout.push(ToolbarAction::new(
                "wb-expand-toggle",
                "Expand workbench width",
                RcIcon::LayoutRightFull.render(px(15.)),
                cx.listener(|app, _, _, cx| app.toggle_workbench_expanded(cx)),
            ));
        }

        let right_actions = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(
                ExpandableToolbar::new(a, "wb-layout", "Workbench layout", layout)
                    .trigger_icon(RcIcon::MoreHorizontal.render(px(15.)))
                    .pin_label("Layout actions")
                    .collapse_label("Collapse layout actions")
                    .direction(ToolbarDirection::Left)
                    .mode(ToolbarMode::Push),
            )
            .when(self.workbench_expanded, |row| {
                row.child(icon_button(
                    a,
                    "wb-restore",
                    RcIcon::LayoutRightPartial,
                    "Restore workbench width",
                    true,
                    false,
                    cx.listener(|app, _, _, cx| app.toggle_workbench_expanded(cx)),
                ))
            })
            .child(self.render_open_in_app_menu(a, cx))
            .child(icon_button(
                a,
                "wb-close-pane",
                RcIcon::Close,
                "Close workbench",
                false,
                false,
                cx.listener(|app, _, _, cx| {
                    app.toggle_inspector(cx);
                }),
            ));

        let header = div()
            .flex_none()
            .h(px(36.))
            .px(s.inset_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .bg(p.canvas.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(header_left.overflow_hidden())
            .child(right_actions);

        let top_body = if self.workbench_launcher_open {
            self.render_workbench_launcher(a, cx)
        } else {
            self.render_extension_body(self.inspector_tab, a, cx)
        };

        let mut main_col = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .flex()
            .flex_col()
            .child(header)
            .child(div().flex_1().min_h_0().overflow_hidden().child(top_body));

        if self.workbench_split_open {
            main_col = main_col.child(self.render_workbench_bottom_split(a, cx));
        }

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas.gpui())
            .flex()
            .flex_row()
            .child(main_col)
            .child(self.render_workbench_rail(a, cx))
            .into_any_element()
    }

    // ---------- 2. terminal (Multi-tab interactive WebSocket PTY + Shell fallback) ----------
    fn render_ext_terminal(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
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
        let mut pty_tabs = div().flex().flex_wrap().items_center().gap(px(4.));
        for pty in &self.active_session.ptys {
            let id = pty.info.id.clone();
            let id_close = id.clone();
            let active = self.active_session.active_pty_id.as_deref() == Some(id.as_str());
            let title = pty
                .info
                .title
                .clone()
                .unwrap_or_else(|| truncate_chars(&pty.info.id, 12));
            pty_tabs = pty_tabs.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        KitButton::new(SharedString::from(format!("pty-tab-{id}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .selected(active)
                            .toggled(active)
                            .h(px(26.))
                            .px(px(6.))
                            .rounded(a.radius())
                            .when(active, |btn| btn.bg(p.selected.gpui()))
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.active_session.active_pty_id = Some(id.clone());
                                app.attach_existing_pty(id.clone(), window, cx);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .size(px(6.))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(if pty.connected {
                                                p.success.gpui()
                                            } else {
                                                p.muted.gpui()
                                            }),
                                    )
                                    .child(
                                        Text::new(a, title)
                                            .role(TextRole::Caption)
                                            .medium(active),
                                    ),
                            ),
                    )
                    .child(icon_button(
                        a,
                        SharedString::from(format!("pty-close-{id_close}")),
                        RcIcon::Close,
                        "Close PTY session",
                        false,
                        false,
                        cx.listener(move |app, _, window, cx| {
                            app.close_pty_tab(id_close.clone(), window, cx);
                        }),
                    )),
            );
        }

        let pty_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(s.gap_sm())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(Eyebrow::new(a, "Interactive PTY"))
                    .child(icon_button(
                        a,
                        "btn-new-pty",
                        RcIcon::Plus,
                        "New PTY session",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.create_and_connect_pty(window, cx);
                        }),
                    )),
            )
            .child(pty_tabs);
        root = root.child(pty_bar);

        if let Some(active_pty) = self
            .active_session
            .active_pty_id
            .as_deref()
            .and_then(|id| self.active_session.ptys.iter().find(|p| p.info.id == id))
            .or_else(|| self.active_session.ptys.first())
        {
            let vt_block = self.render_vt100_terminal_block(a, &active_pty.output, cx);
            let pty_id_sig = active_pty.info.id.clone();
            let pty_id_eof = active_pty.info.id.clone();
            let pty_id_reconn = active_pty.info.id.clone();
            let pty_id_ren = active_pty.info.id.clone();
            let pty_cur_title = active_pty.info.title.clone().unwrap_or_default();
            let pty_disconnected = !active_pty.connected;
            let renaming_this = self.renaming_pty_id.as_deref() == Some(active_pty.info.id.as_str());
            if renaming_this {
                root = root.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().flex_1().min_w_0().child(a.field(
                            "pty-rename-input",
                            &self.pty_rename_input,
                            "PTY title",
                        )))
                        .child(
                            Button::new(a, "pty-rename-save", "Save")
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.commit_rename_pty(window, cx);
                                })),
                        ),
                );
            }
            root = root.child(vt_block).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().flex_1().min_w_0().child(a.field(
                        "pty-stdin-input",
                        &self.pty_input,
                        "PTY stdin",
                    )))
                    .child(
                        Button::new(a, "btn-pty-send", "Send")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.send_active_pty_line(window, cx);
                            })),
                    )
                    .when(pty_disconnected, |row| {
                        row.child(
                            Button::new(a, "btn-pty-reconnect", "Reconnect")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.attach_existing_pty(pty_id_reconn.clone(), window, cx);
                                })),
                        )
                    })
                    .child(icon_button(
                        a,
                        "btn-pty-rename",
                        RcIcon::Sliders,
                        "Rename active PTY tab",
                        renaming_this,
                        false,
                        cx.listener(move |app, _, window, cx| {
                            if app.renaming_pty_id.as_deref() == Some(pty_id_ren.as_str()) {
                                app.renaming_pty_id = None;
                            } else {
                                app.renaming_pty_id = Some(pty_id_ren.clone());
                                app.pty_rename_input.update(cx, |st, cx| {
                                    st.set_value(pty_cur_title.clone(), window, cx);
                                    st.focus(window, cx);
                                });
                            }
                            app.notify_workbench(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "btn-pty-ctrlc",
                        RcIcon::Stop,
                        "Send Ctrl+C (SIGINT)",
                        false,
                        false,
                        cx.listener(move |app, _, _, cx| {
                            if let Some(p) = app
                                .active_session
                                .ptys
                                .iter()
                                .find(|p| p.info.id == pty_id_sig)
                                && let Some(tx) = p.stdin_tx.as_ref()
                            {
                                let _ = tx.send("\x03".into());
                            }
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "btn-pty-ctrld",
                        RcIcon::Close,
                        "Send Ctrl+D (EOF)",
                        false,
                        false,
                        cx.listener(move |app, _, _, cx| {
                            if let Some(p) = app
                                .active_session
                                .ptys
                                .iter()
                                .find(|p| p.info.id == pty_id_eof)
                                && let Some(tx) = p.stdin_tx.as_ref()
                            {
                                let _ = tx.send("\x04".into());
                            }
                            cx.notify();
                        }),
                    )),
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
                                r.child(icon_button(
                                    a,
                                    "fs-up",
                                    RcIcon::ArrowUp,
                                    "Parent directory",
                                    false,
                                    false,
                                    cx.listener(move |app, _, window, cx| {
                                        app.open_fs_directory(parent.clone(), window, cx);
                                    }),
                                ))
                            })
                            .child(icon_button(
                                a,
                                "fs-toggle-changes",
                                RcIcon::Review,
                                if self.file_tree_changes_only {
                                    "Changes only (click to show all files)"
                                } else {
                                    "Filter changed files only"
                                },
                                self.file_tree_changes_only,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.file_tree_changes_only = !app.file_tree_changes_only;
                                    cx.notify();
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "fs-refresh",
                                RcIcon::Refresh,
                                "Refresh file tree",
                                false,
                                false,
                                cx.listener(|app, _, window, cx| {
                                    app.load_inspector_tab_data(
                                        InspectorTab::File,
                                        window,
                                        cx,
                                    );
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(div().flex_1().min_w_0().child(a.field(
                        "fs-fuzzy-search",
                        &self.file_search_input,
                        "Fuzzy search files",
                    )))
                    .child(
                        Button::new(a, "fs-search-btn", "Find")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.search_workspace_files_action(window, cx);
                            })),
                    )
                    .when(!self.file_search_results.is_empty(), |row| {
                        row.child(
                            Button::new(a, "fs-search-clear", "Clear")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.file_search_results.clear();
                                    app.file_search_input
                                        .update(cx, |st, cx| st.set_value("", window, cx));
                                    app.notify_workbench(cx);
                                })),
                        )
                    }),
            );

        if !self.open_file_tabs.is_empty() {
            let mut open_tabs_row = div().flex().flex_wrap().items_center().gap(px(4.));
            for (ti, tab_path) in self.open_file_tabs.iter().enumerate() {
                let tp_open = tab_path.clone();
                let tp_close = tab_path.clone();
                let is_cur = self.active_session.fs_selected_file.as_deref() == Some(tab_path.as_str());
                open_tabs_row = open_tabs_row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("fs-tab-{ti}")),
                                directory_basename(tab_path),
                            )
                            .variant(if is_cur {
                                ButtonVariant::Secondary
                            } else {
                                ButtonVariant::Ghost
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.open_fs_file(tp_open.clone(), window, cx);
                            })),
                        )
                        .child(icon_button(
                            a,
                            SharedString::from(format!("fs-tab-x-{ti}")),
                            RcIcon::Close,
                            "Close file tab",
                            false,
                            false,
                            cx.listener(move |app, _, window, cx| {
                                app.close_file_tab(&tp_close, window, cx);
                            }),
                        )),
                );
            }
            root = root.child(open_tabs_row);
        }

        if !self.file_search_results.is_empty() {
            let mut hits = div().flex().flex_col().gap(px(2.));
            for (idx, hit) in self.file_search_results.iter().take(40).enumerate() {
                let hpath = hit.path.clone();
                let is_dir = hit.is_dir();
                hits = hits.child(
                    Button::new(
                        a,
                        SharedString::from(format!("fs-hit-{idx}")),
                        truncate_chars(&hit.path, 56),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .block(true)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        if is_dir {
                            app.open_fs_directory(hpath.clone(), window, cx);
                        } else {
                            app.open_file_in_tab(hpath.clone(), window, cx);
                        }
                    })),
                );
            }
            root = root.child(
                Card::new(a)
                    .padding(CardPadding::Sm)
                    .child(Eyebrow::new(
                        a,
                        format!("Search Results ({})", self.file_search_results.len()),
                    ))
                    .child(hits),
            );
        }

        let changed_files: std::collections::BTreeSet<String> = self
            .active_session
            .diffs
            .iter()
            .map(|d| d.file.replace('\\', "/"))
            .collect();
        let filtered_entries: Vec<&redcode_client::FsEntry> = if self.file_tree_changes_only {
            self.active_session
                .fs_entries
                .iter()
                .filter(|entry| {
                    let norm = entry.path.replace('\\', "/");
                    if entry.is_dir() {
                        changed_files
                            .iter()
                            .any(|cf| cf.starts_with(&format!("{norm}/")) || cf == &norm)
                    } else {
                        changed_files
                            .iter()
                            .any(|cf| cf == &norm || cf.ends_with(&format!("/{norm}")))
                    }
                })
                .collect()
        } else {
            self.active_session.fs_entries.iter().collect()
        };

        if filtered_entries.is_empty() {
            root = root.child(
                EmptyState::new(
                    a,
                    "fs-empty",
                    if self.file_tree_changes_only {
                        "No changed files in this folder"
                    } else {
                        "No files loaded"
                    },
                )
                .description(if self.file_tree_changes_only {
                    "Toggle Changes Only off to browse all project files, or check Review for full diffs."
                } else {
                    "Click Refresh to list project files via /api/fs/list."
                }),
            );
        } else {
            let mut list = div().flex().flex_col().gap(px(2.));

            for (idx, entry) in filtered_entries.into_iter().take(120).enumerate() {
                let is_dir = entry.is_dir();
                let target = entry.path.clone();
                let selected = self.active_session.fs_selected_file.as_deref()
                    == Some(entry.path.as_str());
                let entry_icon = if is_dir {
                    RcIcon::Folder
                } else {
                    RcIcon::FileCode
                };
                let git_badge = self
                    .vcs_file_statuses
                    .get(&entry.path.replace('\\', "/"))
                    .cloned();
                let row_content = div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .min_w_0()
                            .flex_1()
                            .text_color(if selected || is_dir {
                                p.ink.gpui()
                            } else {
                                p.muted.gpui()
                            })
                            .child(entry_icon.render(px(13.)))
                            .child(
                                Text::new(a, entry.name.clone())
                                    .role(TextRole::Caption)
                                    .medium(is_dir || selected),
                            ),
                    )
                    .when_some(git_badge, |r, st| {
                        let tone = match st.to_uppercase().as_str() {
                            "A" | "ADDED" | "??" | "UNTRACKED" => Tone::Success,
                            "D" | "DELETED" => Tone::Danger,
                            _ => Tone::Warning,
                        };
                        r.child(
                            Badge::new(a, SharedString::from(format!("fs-git-{idx}")), st)
                                .tone(tone),
                        )
                    })
                    .when_some(entry.size, |r, sz| {
                        r.child(
                            Text::new(a, format!("{sz} B"))
                                .role(TextRole::Caption)
                                .muted(true),
                        )
                    });
                list = list.child(
                    KitButton::new(SharedString::from(format!("fs-entry-{idx}")))
                        .ghost()
                        .compact()
                        .with_size(Size::Small)
                        .w_full()
                        .h(px(26.))
                        .px(px(6.))
                        .rounded(a.radius())
                        .selected(selected)
                        .when(selected, |btn| btn.bg(p.selected.gpui()))
                        .on_click(cx.listener(move |app, _, window, cx| {
                            if is_dir {
                                app.open_fs_directory(target.clone(), window, cx);
                            } else {
                                app.open_file_in_tab(target.clone(), window, cx);
                            }
                        }))
                        .child(row_content),
                );
            }
            root = root.child(Card::new(a).padding(CardPadding::Sm).child(list));
        }

        if let (Some(path), Some(content)) = (
            self.active_session.fs_selected_file.as_ref(),
            self.active_session.fs_file_content.as_ref(),
        ) {
            let ws_dir = self.active_directory(cx);
            root = root
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s.gap_sm())
                        .child(Eyebrow::new(a, path.clone()))
                        .child(
                            Button::new(
                                a,
                                "fs-preview-source-toggle",
                                if self.file_preview_source_mode {
                                    "Rich Preview"
                                } else {
                                    "Raw Source"
                                },
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, _, cx| {
                                app.file_preview_source_mode = !app.file_preview_source_mode;
                                app.notify_workbench(cx);
                            })),
                        ),
                )
                .child(div().flex().items_center().gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field("file-quote-range", &self.file_quote_range, "Lines to quote")))
                    .child(Button::new(a, "file-quote", "Quote in chat")
                        .variant(ButtonVariant::Secondary).size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, window, cx| {
                            let Some(path) = app.active_session.fs_selected_file.as_deref() else { return; };
                            let Some(body) = app.active_session.fs_file_content.as_deref() else { return; };
                            let range = app.file_quote_range.read(cx).value();
                            match crate::composer::quote_lines(path, body, range.trim()) {
                                Ok(quote) => {
                                    let draft = app.composer_input.read(cx).value();
                                    let text = if draft.is_empty() { quote } else { format!("{draft}\n\n{quote}") };
                                    app.composer_mode = crate::composer::ComposerMode::Normal;
                                    app.set_composer_text_and_focus(text, window, cx);
                                    app.status_banner = None;
                                }
                                Err(error) => app.status_banner = Some(error.into()),
                            }
                            cx.notify();
                        }))))
                .child(self.render_rich_file_preview(a, path, content, &ws_dir));
        }

        root.into_any_element()
    }

    // ---------- 4. context (Compact Context Window + BreakdownBars + 2-col metrics) ----------
    fn render_ext_context(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        fn fmt_compact(v: f64) -> String {
            let abs = v.abs();
            if abs >= 1_000_000_000.0 {
                format!("{:.2}B", v / 1_000_000_000.0)
            } else if abs >= 1_000_000.0 {
                format!("{:.1}M", v / 1_000_000.0)
            } else if abs >= 1_000.0 {
                let k = v / 1_000.0;
                if (k.fract()).abs() < 0.05 {
                    format!("{:.0}k", k)
                } else {
                    format!("{:.1}k", k)
                }
            } else {
                format!("{:.0}", v)
            }
        }

        fn kv_cell(a: &Appearance, label: &str, value: String) -> Div {
            let p = a.palette();
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(6.))
                .px(px(6.))
                .py(px(3.))
                .rounded(a.radius())
                .bg(p.sunken.gpui())
                .child(
                    Text::new(a, label.to_string())
                        .role(TextRole::Caption)
                        .muted(true),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .font_family(a.mono_family())
                        .text_size(a.text_size(TextRole::Caption))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink.gpui())
                        .child(value),
                )
        }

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
        let model_context_limit = current
            .and_then(|ses| ses.model.as_ref())
            .and_then(|mref| {
                self.models.iter().find(|m| {
                    mref.model_id
                        .as_deref()
                        .is_some_and(|mid| m.id == mid || m.model_id.as_deref() == Some(mid))
                })
            })
            .map(|m| m.limit.context as f64)
            .filter(|&c| c > 0.0)
            .unwrap_or(200_000.0);
        let pct_f64 = pct
            .map(|p| p as f64)
            .unwrap_or_else(|| ((used_tokens / model_context_limit.max(1.0)) * 100.0).clamp(0.0, 100.0));
        let tone = if pct_f64 >= 90.0 {
            Tone::Danger
        } else if pct_f64 >= 75.0 {
            Tone::Warning
        } else {
            Tone::Success
        };
        let meter_summary: SharedString = format!(
            "{} / {} · {}",
            fmt_compact(used_tokens.max(0.0)),
            fmt_compact(model_context_limit),
            pct.map(|p| format!("{p}%"))
                .unwrap_or_else(|| format!("{pct_f64:.0}%"))
        )
        .into();

        let family_cost: f64 = current
            .map(|ses| {
                let ids = crate::state::session_tree_ids(&self.sessions, &ses.id);
                self.sessions
                    .iter()
                    .filter(|s| ids.iter().any(|id| id == &s.id))
                    .filter_map(|s| s.cost)
                    .sum()
            })
            .unwrap_or(0.0);
        let source_msgs = if self.active_session.context_messages.is_empty() {
            &self.active_session.messages
        } else {
            &self.active_session.context_messages
        };
        let bd = compute_context_breakdown(source_msgs);
        let tokens = current.and_then(|ses| ses.tokens.as_ref());

        let header_card = Card::new(a)
            .padding(CardPadding::Sm)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        Meter::new(a, "ctx-window-meter", "Context Window", pct_f64)
                            .tone(tone)
                            .format_value(move |_| meter_summary.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                Button::new(a, "btn-compact-context", "Compact")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.compact_active_session(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "btn-export-context", "Export")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.export_active_session(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "btn-refresh-context", "Refresh")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.load_inspector_tab_data(
                                            InspectorTab::Context,
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(kv_cell(
                                        a,
                                        "Limit",
                                        format!("{} tok", fmt_compact(model_context_limit)),
                                    ))
                                    .child(kv_cell(a, "Spend", format!("${family_cost:.4}"))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(kv_cell(a, "Messages", bd.total_messages.to_string()))
                                    .child(kv_cell(
                                        a,
                                        "Cache",
                                        tokens
                                            .map(|t| fmt_compact(t.cache.read))
                                            .unwrap_or_else(|| "0".into()),
                                    )),
                            ),
                    ),
            );

        let mut root = div()
            .id("ext-context-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .child(header_card);

        let p = a.palette();
        let mut breakdown_col = div().flex().flex_col().gap(px(10.));
        let mut has_breakdown = false;

        if let Some(t) = tokens {
            let tok_items = vec![
                BreakdownItem::new("in", "Input", t.input.max(0.0)),
                BreakdownItem::new("out", "Output", t.output.max(0.0)),
                BreakdownItem::new("rsn", "Reasoning", t.reasoning.max(0.0)),
                BreakdownItem::new("cache", "Cache", t.cache.read.max(0.0)),
            ];
            if t.input + t.output + t.reasoning + t.cache.read > 0.0
                && let Ok(bar) = BreakdownBar::new(a, "ctx-tokens-bar", "Tokens", tok_items)
            {
                breakdown_col = breakdown_col.child(bar.format(fmt_compact));
                has_breakdown = true;
            }
        }

        let payload_total = bd.user_chars + bd.assistant_chars + bd.tool_chars + bd.system_chars;
        let payload_items = vec![
            BreakdownItem::new("usr", "User", bd.user_chars as f64),
            BreakdownItem::new("ast", "Assistant", bd.assistant_chars as f64),
            BreakdownItem::new("tool", "Tools", bd.tool_chars as f64),
            BreakdownItem::new("sys", "System", bd.system_chars as f64),
        ];
        if payload_total > 0
            && let Ok(bar) =
                BreakdownBar::new(a, "ctx-payload-bar", "Payload (chars)", payload_items)
        {
            if has_breakdown {
                breakdown_col = breakdown_col.child(div().w_full().h(px(1.)).bg(p.border.gpui()));
            }
            breakdown_col = breakdown_col.child(bar.format(fmt_compact));
            has_breakdown = true;
        }

        if has_breakdown {
            root = root.child(Card::new(a).padding(CardPadding::Sm).child(breakdown_col));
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

        let active_children = child_sessions
            .iter()
            .filter(|c| self.active_sessions.contains(&c.id))
            .count();
        let exec_stats = PropertyPanel::new(a)
            .title("Execution Summary")
            .property("Subagent sessions", child_sessions.len().to_string())
            .property("Active now", active_children.to_string())
            .property("Background monitors", self.active_session.monitors.len().to_string())
            .property("PTY terminals", self.active_session.ptys.len().to_string());

        let mut root = div()
            .id("ext-exec-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(exec_stats)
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
                let raw_op = m
                    .summary
                    .as_deref()
                    .filter(|v| !v.trim().is_empty())
                    .or_else(|| m.name.as_deref().filter(|v| !v.trim().is_empty()))
                    .unwrap_or(&m.id);
                let title = format_monitor_title(raw_op);
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(Text::new(a, title).role(TextRole::Body))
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
            let g_root = graph.get("data").unwrap_or(graph);
            let nodes = g_root
                .get("nodes")
                .or_else(|| g_root.get("jobs"))
                .or_else(|| g_root.get("items"))
                .and_then(|v| v.as_array());
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Eyebrow::new(a, "Execution Graph"))
                    .child(
                        Button::new(
                            a,
                            "exec-raw-toggle",
                            if self.exec_graph_raw_open {
                                "Hide Raw JSON"
                            } else {
                                "Show Raw JSON"
                            },
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.exec_graph_raw_open = !app.exec_graph_raw_open;
                            app.notify_workbench(cx);
                        })),
                    ),
            );
            if let Some(arr) = nodes {
                for (ni, node) in arr.iter().take(24).enumerate() {
                    let title = node
                        .get("title")
                        .or_else(|| node.get("name"))
                        .or_else(|| node.get("id"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Execution node")
                        .to_owned();
                    let kind = node
                        .get("kind")
                        .or_else(|| node.get("type"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("job")
                        .to_owned();
                    let st = node
                        .get("status")
                        .or_else(|| node.get("state"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("active")
                        .to_owned();
                    let tone = match st.as_str() {
                        "running" | "active" => Tone::Success,
                        "failed" | "error" => Tone::Danger,
                        "waiting" | "queued" => Tone::Warning,
                        _ => Tone::Neutral,
                    };
                    root = root.child(
                        Card::new(a).padding(CardPadding::Sm).child(
                            div()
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
                                                SharedString::from(format!("eg-k-{ni}")),
                                                kind,
                                            )
                                            .tone(Tone::Neutral),
                                        )
                                        .child(Text::new(a, title).role(TextRole::Caption)),
                                )
                                .child(
                                    Badge::new(a, SharedString::from(format!("eg-s-{ni}")), st)
                                        .tone(tone),
                                ),
                        ),
                    );
                }
            }
            if self.exec_graph_raw_open {
                let pretty = serde_json::to_string_pretty(graph).unwrap_or_default();
                root = root.child(CodeBlock::new(
                    a,
                    "exec-graph-json",
                    pretty.chars().take(4000).collect::<String>(),
                ));
            }
        }

        root.into_any_element()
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

        for (idx, item) in self.active_session.btw_history.iter().rev().enumerate() {
            let reply_copy = item.reply.clone();
            root = root.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, format!("> {}", item.prompt))
                                    .role(TextRole::Caption)
                                    .medium(true),
                            )
                            .child(icon_button(
                                a,
                                SharedString::from(format!("btw-copy-{idx}")),
                                RcIcon::Copy,
                                "Copy answer",
                                false,
                                false,
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        reply_copy.clone(),
                                    ));
                                },
                            )),
                    )
                    .child(crate::markdown::render_markdown_body_streaming(
                        a,
                        &format!("btw-reply-{idx}"),
                        &item.reply,
                        false,
                    )),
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
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Button::new(
                                    a,
                                    "btn-toggle-debug-bar",
                                    if self.debug_bar_open {
                                        "Hide Bottom Bar"
                                    } else {
                                        "Show Bottom Bar"
                                    },
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.debug_bar_open = !app.debug_bar_open;
                                    cx.notify();
                                })),
                            )
                            .child(
                                Button::new(a, "btn-clear-debug", "Clear")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.sse_debug_log.clear();
                                        cx.notify();
                                    })),
                            ),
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

    // ---------- 10. creator (Visual Components & Plugins — 1:1 with RedCode right pane) ----------
    fn render_ext_creator(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let visual_active = self.creator_subtab == 0;
        let plugins_active = self.creator_subtab == 1;
        let project_name = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| directory_basename(&s.location.directory))
            .unwrap_or_else(|| "project".into());

        let sub_header = div()
            .flex_none()
            .h(px(36.))
            .px(s.inset_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .h_full()
                            .flex()
                            .items_center()
                            .border_b_2()
                            .border_color(if visual_active {
                                p.ink.gpui()
                            } else {
                                transparent_black()
                            })
                            .child(icon_button(
                                a,
                                "creator-sub-visual",
                                RcIcon::Layers,
                                "Visual components",
                                visual_active,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.creator_subtab = 0;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .h_full()
                            .flex()
                            .items_center()
                            .border_b_2()
                            .border_color(if plugins_active {
                                p.ink.gpui()
                            } else {
                                transparent_black()
                            })
                            .child(icon_button(
                                a,
                                "creator-sub-plugins",
                                RcIcon::Extensions,
                                "Project plugins",
                                plugins_active,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.creator_subtab = 1;
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(icon_button(
                        a,
                        "btn-refresh-creator",
                        RcIcon::Refresh,
                        "Refresh Creator components & plugins",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_inspector_tab_data(InspectorTab::Creator, window, cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "btn-creator-create",
                        RcIcon::Plus,
                        "Create with Creator agent",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.switch_agent("creator".into(), window, cx);
                        }),
                    )),
            );

        let project_bar = div()
            .flex_none()
            .px(s.inset_md())
            .py(px(8.))
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .justify_between()
            .child(Text::new(a, project_name).role(TextRole::Caption).muted(true))
            .child(
                Button::new(
                    a,
                    "btn-creator-install",
                    if visual_active {
                        "Install component"
                    } else {
                        "Install plugin"
                    },
                )
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .on_click(cx.listener(|app, _, window, cx| {
                    app.load_inspector_tab_data(InspectorTab::Creator, window, cx);
                })),
            );

        let mut content = div()
            .id("ext-creator-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_sm());

        if visual_active {
            if self.active_session.creator_components.is_empty() {
                content = content.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            Text::new(a, "No components installed in this project")
                                .role(TextRole::Body)
                                .medium(true),
                        )
                        .child(
                            Text::new(
                                a,
                                "Ask Creator to build an interactive artifact, then install a published revision here or through its component tool.",
                            )
                            .role(TextRole::Caption)
                            .muted(true),
                        ),
                );
            } else {
                for (idx, comp) in self.active_session.creator_components.iter().enumerate() {
                    let cid_en = comp.id.clone();
                    let cid_dis = comp.id.clone();
                    content = content.child(
                        Card::new(a)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(s.gap_sm())
                                    .child(
                                        Text::new(
                                            a,
                                            comp.name.clone().unwrap_or_else(|| comp.id.clone()),
                                        )
                                        .role(TextRole::Body)
                                        .medium(true),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.))
                                            .child(
                                                Button::new(
                                                    a,
                                                    SharedString::from(format!("ccomp-en-{idx}")),
                                                    "Enable",
                                                )
                                                .variant(ButtonVariant::Ghost)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    app.toggle_creator_component(
                                                        cid_en.clone(),
                                                        true,
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                            )
                                            .child(
                                                Button::new(
                                                    a,
                                                    SharedString::from(format!("ccomp-dis-{idx}")),
                                                    "Disable",
                                                )
                                                .variant(ButtonVariant::Ghost)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    app.toggle_creator_component(
                                                        cid_dis.clone(),
                                                        false,
                                                        window,
                                                        cx,
                                                    );
                                                })),
                                            ),
                                    ),
                            )
                            .when_some(comp.description.clone(), |c, d| {
                                c.child(Text::new(a, d).role(TextRole::Caption).muted(true))
                            }),
                    );
                }
            }
        } else if self.active_session.creator_plugins.is_empty() {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        Text::new(a, "No plugins installed in this project")
                            .role(TextRole::Body)
                            .medium(true),
                    )
                    .child(
                        Text::new(
                            a,
                            "Ask Creator to package a plugin or install a published revision for this workspace.",
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    ),
            );
        } else {
            for (idx, plug) in self.active_session.creator_plugins.iter().enumerate() {
                let pid_en = plug.id.clone();
                let pid_dis = plug.id.clone();
                content = content.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, plug.name.clone().unwrap_or_else(|| plug.id.clone()))
                                    .role(TextRole::Body),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("cplug-{idx}")),
                                            plug.version.clone().unwrap_or_else(|| "installed".into()),
                                        )
                                        .tone(Tone::Success),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("cplug-en-{idx}")),
                                            "Enable",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.toggle_creator_plugin(
                                                pid_en.clone(),
                                                true,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("cplug-dis-{idx}")),
                                            "Disable",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.toggle_creator_plugin(
                                                pid_dis.clone(),
                                                false,
                                                window,
                                                cx,
                                            );
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(sub_header)
            .child(project_bar)
            .child(content)
            .into_any_element()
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
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Button::new(a, "des-vp-desk", "Desktop")
                                    .variant(if self.design_viewport == "desktop" {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.design_viewport = "desktop";
                                        app.notify_workbench(cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "des-vp-ios", "iPhone")
                                    .variant(if self.design_viewport == "iphone" {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.design_viewport = "iphone";
                                        app.notify_workbench(cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "des-vp-and", "Android")
                                    .variant(if self.design_viewport == "android" {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.design_viewport = "android";
                                        app.notify_workbench(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Button::new(a, "des-zm-fit", "Fit")
                                    .variant(if self.design_zoom == "fit" {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.design_zoom = "fit";
                                        app.notify_workbench(cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "des-zm-100", "100%")
                                    .variant(if self.design_zoom == "100%" {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.design_zoom = "100%";
                                        app.notify_workbench(cx);
                                    })),
                            ),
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
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child({
                                            let did_approve = d.id.clone();
                                            Button::new(
                                                a,
                                                SharedString::from(format!("design-app-{idx}")),
                                                "Approve → Plan",
                                            )
                                            .variant(ButtonVariant::Primary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                if let Some(sid) = app.selected_session_id.clone() {
                                                    let client = app.client.clone();
                                                    let did = did_approve.clone();
                                                    app.runtime.spawn(async move {
                                                        let _ = client
                                                            .design_approve(&sid, &did)
                                                            .await;
                                                    });
                                                    app.status_banner = Some(
                                                        "Design approved — handing off to plan."
                                                            .into(),
                                                    );
                                                    app.load_inspector_tab_data(
                                                        InspectorTab::Design,
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }))
                                        })
                                        .child({
                                            let did_reopen = d.id.clone();
                                            Button::new(
                                                a,
                                                SharedString::from(format!("design-reop-{idx}")),
                                                "Reopen",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                if let Some(sid) = app.selected_session_id.clone() {
                                                    let client = app.client.clone();
                                                    let did = did_reopen.clone();
                                                    app.runtime.spawn(async move {
                                                        let _ = client
                                                            .design_reopen(&sid, &did)
                                                            .await;
                                                    });
                                                    app.load_inspector_tab_data(
                                                        InspectorTab::Design,
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            }))
                                        })
                                        .child({
                                            let title_note = d.title.clone().unwrap_or_else(|| d.id.clone());
                                            let vp = self.design_viewport;
                                            Button::new(
                                                a,
                                                SharedString::from(format!("design-ann-{idx}")),
                                                "Annotate → Composer",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.add_composer_comment(
                                                    crate::composer::ComposerCommentChip {
                                                        id: format!("design-{idx}"),
                                                        origin: "design".into(),
                                                        label: format!("Design ({vp}): {title_note}"),
                                                        comment: format!(
                                                            "Feedback on design \"{title_note}\" ({vp} viewport):"
                                                        ),
                                                        path: None,
                                                    },
                                                    cx,
                                                );
                                            }))
                                        })
                                        .when_some(url, |row, u| {
                                            row.child(
                                                Button::new(
                                                    a,
                                                    SharedString::from(format!(
                                                        "design-open-{idx}"
                                                    )),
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
                        ),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 12. browser ----------
    fn render_ext_browser(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let can_back = self.browser_history_cursor.is_some_and(|c| c > 0);
        let can_fwd = self
            .browser_history_cursor
            .is_some_and(|c| c + 1 < self.browser_history.len());
        let mut hist_chips = div().flex().flex_wrap().gap(px(4.));
        for (idx, u) in self.browser_history.iter().rev().take(8).enumerate() {
            let target = u.clone();
            hist_chips = hist_chips.child(
                Button::new(
                    a,
                    SharedString::from(format!("br-hist-{idx}")),
                    truncate_chars(u, 36),
                )
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, window, cx| {
                    app.browser_navigate(target.clone(), window, cx);
                })),
            );
        }
        div()
            .id("ext-browser-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "Browser Preview & Page Notes").level(3))
            .child(
                Card::new(a)
                    .child(Eyebrow::new(a, "URL Bar & Navigation"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(icon_button(
                                a,
                                "br-back",
                                RcIcon::ArrowLeft,
                                "Back",
                                false,
                                !can_back,
                                cx.listener(|app, _, window, cx| {
                                    app.browser_step_history(-1, window, cx);
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "br-fwd",
                                RcIcon::ArrowRight,
                                "Forward",
                                false,
                                !can_fwd,
                                cx.listener(|app, _, window, cx| {
                                    app.browser_step_history(1, window, cx);
                                }),
                            ))
                            .child(div().flex_1().min_w_0().child(a.field(
                                "br-url-input",
                                &self.browser_url_input,
                                "URL",
                            )))
                            .child(
                                Button::new(a, "btn-preview-browser-ui", "Preview")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        let url = app.browser_url_input.read(cx).value().to_string();
                                        app.new_browser_tab(Some(url.trim()), cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "btn-open-browser-ui", "Open ↗")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        let u = app.browser_url_input.read(cx).value().to_string();
                                        app.browser_navigate(u, window, cx);
                                    })),
                            ),
                    )
                    .when(!self.browser_history.is_empty(), |c| c.child(hist_chips)),
            )
            .child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Attach Page Note to Composer"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                "br-note-input",
                                &self.browser_note_input,
                                "Page note",
                            )))
                            .child(
                                Button::new(a, "br-note-attach", "Attach")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        let note = app.browser_note_input.read(cx).value().trim().to_owned();
                                        let cur_url = app.browser_url_input.read(cx).value().trim().to_owned();
                                        if !note.is_empty() {
                                            app.browser_note_input
                                                .update(cx, |st, cx| st.set_value("", window, cx));
                                            app.add_composer_comment(
                                                crate::composer::ComposerCommentChip {
                                                    id: format!("browser-{}", app.composer_comments.len() + 1),
                                                    origin: "browser".into(),
                                                    label: format!("Page: {}", truncate_chars(&cur_url, 32)),
                                                    comment: format!("[{cur_url}] {note}"),
                                                    path: None,
                                                },
                                                cx,
                                            );
                                            app.status_banner = Some("Attached browser note to Composer.".into());
                                            cx.notify();
                                        }
                                    })),
                            ),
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
            .child(self.render_https_tunnel_card(a, cx))
            .child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Custom HTTPS Relay URL"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                "pair-relay-url",
                                &self.relay_url_input,
                                "Relay URL",
                            )))
                            .child(
                                Button::new(a, "pair-relay-apply", "Configure Relay")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.configure_custom_relay_action(window, cx);
                                    })),
                            ),
                    ),
            )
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
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                Button::new(a, "btn-copy-pair-code", "Copy Code")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_code.clone(),
                                        ));
                                        app.status_banner = Some("Pairing code copied.".into());
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new(a, "btn-cancel-pair-code", "Cancel Code")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.cancel_active_pairing_code(window, cx);
                                    })),
                            ),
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
        let mut root = div()
            .id("ext-ssh-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(Heading::new(a, "SSH Targets & Remote Tunnels").level(3))
            .child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Add SSH Target"))
                    .child(a.field("ssh-label", &self.ssh_label_input, "Label"))
                    .child(a.field("ssh-host", &self.ssh_host_input, "Host / IP"))
                    .child(
                        div()
                            .flex()
                            .gap(s.gap_sm())
                            .child(div().flex_1().child(a.field(
                                "ssh-user",
                                &self.ssh_user_input,
                                "User",
                            )))
                            .child(div().w(px(90.)).child(a.field(
                                "ssh-port",
                                &self.ssh_port_input,
                                "Port",
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(s.gap_sm())
                            .child(
                                Button::new(a, "btn-ssh-add", "+ Save SSH Target")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.add_ssh_target_from_inputs(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(
                                    a,
                                    "btn-ssh-open-servers",
                                    "Multi-Server Profiles",
                                )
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
                            ),
                    ),
            );

        for (idx, t) in self.ssh_targets.iter().enumerate() {
            let cmd = format!(
                "ssh -p {} -L 35555:127.0.0.1:35555 {}@{}",
                t.port, t.user, t.host
            );
            let cmd_copy = cmd.clone();
            let tid_rm = t.id.clone();
            root = root.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, format!("{} ({}@{}:{})", t.label, t.user, t.host, t.port))
                                    .role(TextRole::Caption)
                                    .medium(true),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("ssh-copy-{idx}")),
                                            "Copy Tunnel",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.copy_text(cmd_copy.clone(), "SSH tunnel command", cx);
                                        })),
                                    )
                                    .child(icon_button(
                                        a,
                                        SharedString::from(format!("ssh-rm-{idx}")),
                                        RcIcon::Trash,
                                        "Remove SSH target",
                                        false,
                                        false,
                                        cx.listener(move |app, _, _, cx| {
                                            app.remove_ssh_target(&tid_rm, cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(CodeBlock::new(
                        a,
                        SharedString::from(format!("ssh-cmd-{idx}")),
                        cmd,
                    )),
            );
        }
        root.into_any_element()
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
            .child(self.render_wsl_native_card(a, cx))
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
    fn render_ext_updater(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let daemon_ver = match &self.connection {
            crate::state::ConnectionState::Connected(info) => info.version.clone(),
            _ => "Disconnected".into(),
        };
        let mut root = div()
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
                    .property("Client", "RedCode Desktop 0.1.0")
                    .property("Daemon Version", daemon_ver)
                    .property("Channel", "Local workspace build"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-upd-check", "Check for Updates")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.check_for_desktop_updates(window, cx);
                            })),
                    )
                    .child(
                        Button::new(
                            a,
                            "btn-upd-notes",
                            if self.updater_notes_open {
                                "Hide What's New"
                            } else {
                                "What's New"
                            },
                        )
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.updater_notes_open = !app.updater_notes_open;
                            app.notify_workbench(cx);
                        })),
                    ),
            );
        if let Some(ref st) = self.updater_check_status {
            root = root.child(
                Text::new(a, st.clone())
                    .role(TextRole::Caption)
                    .muted(true),
            );
        }
        if self.updater_notes_open {
            root = root.child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Release Notes — RedCode Desktop"))
                    .child(Text::new(
                        a,
                        "• Native desktop engine with low memory footprint and smooth scrolling\n• Full Home Dashboard charts, 18 Workbench extensions, 12 Agents Hub views, and 16 Settings pages\n• Full Dark & Light themes with configurable density and motion",
                    ).role(TextRole::Caption)),
            );
        }
        root.into_any_element()
    }

    // ---------- 18. microsoft-office ----------
    fn render_ext_office(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let ws_dir = self.active_directory(cx);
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
            for (idx, f) in office_files.into_iter().take(25).enumerate() {
                let p_prev = f.path.clone();
                let p_os = if std::path::Path::new(&f.path).is_absolute() {
                    f.path.clone()
                } else {
                    std::path::PathBuf::from(&ws_dir)
                        .join(&f.path)
                        .display()
                        .to_string()
                };
                root = root.child(
                    Card::new(a).padding(CardPadding::Sm).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(Text::new(a, f.path.clone()).role(TextRole::Code))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("off-prev-{idx}")),
                                            "Preview",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.open_office_file_preview(
                                                p_prev.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("off-os-{idx}")),
                                            "Open in OS",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.open_path_in_app("explorer", &p_os, cx);
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }
        if let (Some(sel), Some(content)) = (
            self.office_selected_file.as_ref(),
            self.office_preview_content.as_ref(),
        ) {
            root = root
                .child(Eyebrow::new(a, format!("Preview · {sel}")))
                .child(self.render_rich_file_preview(a, sel, content, &ws_dir));
        }
        root.into_any_element()
    }
}
