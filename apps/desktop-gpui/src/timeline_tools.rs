//! Wave 2 — Rich Session Timeline & `session-ui` Parity:
//! - Specialized renderers for all 17 RedCode tool kinds (`read`, `list`, `glob`, `grep`,
//!   `webfetch`, `websearch`, `subagent`, `execute`, `shell`, `edit`, `write`, `patch`,
//!   `question`, `ask_form`, `present_view`, `checkpoint`, `skill`)
//! - Floating collapsible `Outputs` summary card (`Outputs` / `Subagents` / `Sources`)
//! - End-of-turn `TurnChangesCard` (`Edited N files +X -Y` + `View changes` + `Undo`)
//! - `SessionAncestorTrail` breadcrumbs & `SessionRunningMenu` dropdown in Session Header
//! - Live bottom turn status with `Ctrl+B` move-to-background action.

use crate::app::RedcodeDesktop;
use crate::icons::{GhostMenuItem, RcIcon, ghost_chip_dropdown};
use crate::state::{
    InspectorTab, ToolStep, session_ancestors, session_display_title, truncate_chars,
};
use redcode_client::SessionInfo;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{Badge, Button, ButtonVariant, Card, Eyebrow, StatusIndicator, Text, Tone},
    gpui::{prelude::FluentBuilder as _, *},
};

/// Renders a specialized tool step row matching `packages/session-ui/src/tools/tool-renderer.tsx`
/// across all 17 built-in RedCode tool types.
pub fn render_specialized_tool_step(
    app: &RedcodeDesktop,
    a: &Appearance,
    idx: usize,
    step: &ToolStep,
    cx: &mut Context<RedcodeDesktop>,
) -> AnyElement {
    let p = a.palette();
    let name_lower = step.name.to_lowercase();
    let status_tone = match step.status.as_str() {
        "completed" => Tone::Success,
        "error" | "failed" => Tone::Danger,
        "running" | "pending" => Tone::Info,
        _ => Tone::Neutral,
    };
    let dot_color = match step.status.as_str() {
        "completed" => p.success.gpui(),
        "error" | "failed" => p.danger.gpui(),
        "running" | "pending" => p.primary.gpui(),
        _ => p.muted.gpui(),
    };
    let detail = step.detail.clone().unwrap_or_default();

    let (icon, verb, action_tab): (RcIcon, &'static str, Option<InspectorTab>) =
        match name_lower.as_str() {
            "read" => (RcIcon::FileTree, "Read", Some(InspectorTab::File)),
            "list" => (RcIcon::Folder, "Listed", Some(InspectorTab::File)),
            "glob" => (RcIcon::Search, "Glob", Some(InspectorTab::File)),
            "grep" => (RcIcon::Search, "Searched", Some(InspectorTab::File)),
            "webfetch" => (RcIcon::Globe, "Fetched", Some(InspectorTab::Browser)),
            "websearch" => (RcIcon::Globe, "Web search", Some(InspectorTab::Browser)),
            "subagent" | "task" => (RcIcon::Activity, "Subagent", Some(InspectorTab::Execution)),
            "execute" => (RcIcon::Console, "Executed code", Some(InspectorTab::Execution)),
            "shell" | "bash" => (RcIcon::Terminal, "Shell", Some(InspectorTab::Terminal)),
            "edit" => (RcIcon::Review, "Edited", Some(InspectorTab::Review)),
            "write" => (RcIcon::FileTree, "Wrote", Some(InspectorTab::Review)),
            "patch" => (RcIcon::Review, "Patched", Some(InspectorTab::Review)),
            "question" => (RcIcon::Help, "Question", None),
            "ask_form" => (RcIcon::Help, "Form", None),
            "present_view" => (RcIcon::Sparkles, "Interactive view", Some(InspectorTab::Creator)),
            "checkpoint" => (RcIcon::CircleCheck, "Checkpoint", Some(InspectorTab::Delivery)),
            "skill" => (RcIcon::Sparkles, "Loaded skill", Some(InspectorTab::Delivery)),
            _ => (RcIcon::Sliders, "Tool", None),
        };

    // Match child session for `subagent`/`task` steps so user can jump straight into child tab.
    let child_match = if matches!(name_lower.as_str(), "subagent" | "task") {
        app.selected_session_id.as_deref().and_then(|parent_id| {
            app.sessions.iter().find(|s| {
                s.parent_id.as_deref() == Some(parent_id)
                    && (!detail.is_empty()
                        && session_display_title(s)
                            .to_lowercase()
                            .contains(&detail.to_lowercase().chars().take(16).collect::<String>()))
            })
        })
    } else {
        None
    };

    let mut row = div()
        .id(SharedString::from(format!("tool-step-{idx}-{}", step.name)))
        .px(px(6.))
        .py(px(3.))
        .rounded(a.radius())
        .hover(|st| st.bg(p.hover.gpui()))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().size(px(5.)).flex_none().rounded_full().bg(dot_color))
                .child(div().text_color(p.muted.gpui()).child(icon.render(px(12.))))
                .child(
                    Text::new(a, verb)
                        .role(TextRole::Caption)
                        .medium(true),
                )
                .when(verb == "Tool", |r| {
                    r.child(Text::new(a, step.name.clone()).role(TextRole::Code))
                })
                .when(!detail.is_empty(), |r| {
                    r.child(
                        div().flex_1().min_w_0().overflow_hidden().child(
                            Text::new(a, truncate_chars(&detail, 64))
                                .role(if matches!(name_lower.as_str(), "shell" | "bash" | "execute") {
                                    TextRole::Code
                                } else {
                                    TextRole::Caption
                                })
                                .muted(true),
                        ),
                    )
                }),
        );

    let mut right = div().flex_none().flex().items_center().gap(px(4.));
    if step.status == "error" || step.status == "failed" {
        right = right.child(
            Badge::new(
                a,
                SharedString::from(format!("tool-err-{idx}")),
                "Failed",
            )
            .tone(status_tone),
        );
    }
    if let Some(child) = child_match {
        let cid = child.id.clone();
        right = right.child(
            Button::new(
                a,
                SharedString::from(format!("tool-sub-open-{idx}")),
                "Open →",
            )
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Sm)
            .on_click(cx.listener(move |app, _, window, cx| {
                app.select_session(cid.clone(), window, cx);
            })),
        );
    } else if let Some(tab) = action_tab {
        let jump_label = match tab {
            InspectorTab::Review => "Diff",
            InspectorTab::Terminal => "Term",
            InspectorTab::File => "File",
            InspectorTab::Browser => "Web",
            InspectorTab::Execution => "Graph",
            InspectorTab::Delivery => "Delivery",
            InspectorTab::Creator => "Studio",
            _ => "Open",
        };
        right = right.child(
            Button::new(
                a,
                SharedString::from(format!("tool-jump-{idx}")),
                jump_label,
            )
            .variant(ButtonVariant::Ghost)
            .size(ControlSize::Sm)
            .on_click(cx.listener(move |app, _, window, cx| {
                app.open_inspector_ext(tab, window, cx);
            })),
        );
    }

    row = row.child(right);
    row.into_any_element()
}

impl RedcodeDesktop {
    /// Renders `SessionAncestorTrail` breadcrumbs (`Root / Parent /`) when viewing a child subagent.
    pub fn render_session_ancestor_trail(
        &self,
        session: &SessionInfo,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ancestors = session_ancestors(&self.sessions, session);
        if ancestors.is_empty() {
            return div().into_any_element();
        }
        let mut row = div().flex().items_center().gap(px(3.));
        for (idx, anc) in ancestors.into_iter().enumerate() {
            let aid = anc.id.clone();
            let title = truncate_chars(&session_display_title(anc), 18);
            row = row
                .child(
                    Button::new(a, SharedString::from(format!("anc-{idx}")), title)
                        .variant(ButtonVariant::Ghost)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_session(aid.clone(), window, cx);
                        })),
                )
                .child(Text::new(a, "/").role(TextRole::Caption).muted(true));
        }
        row.into_any_element()
    }

    /// Renders `SessionRunningMenu` in Session Header listing running child subagents & shells
    /// with click-to-open and individual Stop actions.
    pub fn render_session_running_menu(
        &self,
        session: &SessionInfo,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let owner_id = session
            .parent_id
            .as_deref()
            .unwrap_or(session.id.as_str());
        let running_children: Vec<&SessionInfo> = self
            .sessions
            .iter()
            .filter(|s| {
                s.parent_id.as_deref() == Some(owner_id) && self.active_sessions.contains(&s.id)
            })
            .collect();
        let running_shells = self
            .active_session
            .monitors
            .iter()
            .filter(|m| m.status.as_deref() == Some("active") || m.status.as_deref() == Some("running"))
            .count();
        let total = running_children.len() + running_shells;
        if total == 0 {
            return div().into_any_element();
        }

        let weak = cx.entity().downgrade();
        let mut actions: Vec<GhostMenuItem> = Vec::new();
        for child in &running_children {
            let cid = child.id.clone();
            let cid_stop = child.id.clone();
            let agent_name = child.agent.clone().unwrap_or_else(|| "subagent".into());
            let title = truncate_chars(&session_display_title(child), 28);
            let w1 = weak.clone();
            actions.push(GhostMenuItem::new(
                format!("● {agent_name}: {title} → Open"),
                move |window, cx| {
                    let _ = w1.update(cx, |app, cx| {
                        app.select_session(cid.clone(), window, cx);
                    });
                },
            ));
            let w2 = weak.clone();
            actions.push(GhostMenuItem::new(
                format!("■ Stop {title}"),
                move |window, cx| {
                    let _ = w2.update(cx, |app, cx| {
                        let client = app.client.clone();
                        let sid = cid_stop.clone();
                        app.runtime.spawn(async move {
                            let _ = client.interrupt_session(&sid).await;
                        });
                        app.status_banner = Some("Interrupt sent to subagent.".into());
                        let _ = window;
                        cx.notify();
                    });
                },
            ));
        }
        if running_shells > 0 {
            let w3 = weak.clone();
            actions.push(GhostMenuItem::new(
                format!("View {running_shells} active monitor(s) in Execution"),
                move |window, cx| {
                    let _ = w3.update(cx, |app, cx| {
                        app.open_inspector_ext(InspectorTab::Execution, window, cx);
                    });
                },
            ));
        }

        ghost_chip_dropdown(
            a,
            "session-running-menu",
            Some(a.palette().success.gpui()),
            None,
            format!("{total} working"),
            true,
            true,
            "Active subagents and background monitors",
            Anchor::TopLeft,
            actions,
        )
    }

    /// Renders collapsible `Outputs` summary card (Outputs / Subagents / Sources) at top of timeline.
    pub fn render_outputs_summary_card(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(active_id) = self.selected_session_id.as_deref() else {
            return div().into_any_element();
        };
        let diffs_count = self.active_session.diffs.len();
        let children: Vec<&SessionInfo> = self
            .sessions
            .iter()
            .filter(|s| s.parent_id.as_deref() == Some(active_id))
            .collect();
        let designs_count = self.active_session.designs.len();
        if diffs_count == 0 && children.is_empty() && designs_count == 0 {
            return div().into_any_element();
        }
        let p = a.palette();
        let s = a.spatial();

        let total_add: u64 = self.active_session.diffs.iter().map(|d| d.additions as u64).sum();
        let total_del: u64 = self.active_session.diffs.iter().map(|d| d.deletions as u64).sum();

        let mut summary_parts = Vec::new();
        if diffs_count > 0 {
            summary_parts.push(format!("{diffs_count} files (+{total_add} -{total_del})"));
        }
        if !children.is_empty() {
            summary_parts.push(format!("{} subagents", children.len()));
        }
        if designs_count > 0 {
            summary_parts.push(format!("{designs_count} designs"));
        }

        let mut card = div()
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
                    .id("outputs-card-toggle")
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.outputs_card_expanded = !app.outputs_card_expanded;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(Text::new(a, "Outputs").role(TextRole::Caption).medium(true))
                            .child(
                                Text::new(a, summary_parts.join(" · "))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    )
                    .child(
                        Text::new(a, if self.outputs_card_expanded { "⌃" } else { "⌄" })
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            );

        if self.outputs_card_expanded {
            if diffs_count > 0 {
                card = card.child(Eyebrow::new(a, "Modified Files"));
                for (idx, d) in self.active_session.diffs.iter().take(5).enumerate() {
                    let fname = d.file.clone();
                    card = card.child(
                        div()
                            .id(SharedString::from(format!("out-diff-{idx}")))
                            .px(px(4.))
                            .py(px(2.))
                            .rounded(a.radius())
                            .hover(|st| st.bg(p.hover.gpui()))
                            .cursor_pointer()
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.active_session.selected_diff_file = Some(fname.clone());
                                app.open_inspector_ext(InspectorTab::Review, window, cx);
                            }))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Text::new(a, truncate_chars(&d.file, 54)).role(TextRole::Code))
                            .child(
                                Text::new(a, format!("+{} -{}", d.additions, d.deletions))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    );
                }
            }
            if !children.is_empty() {
                card = card.child(Eyebrow::new(a, "Subagents"));
                for (idx, child) in children.iter().take(5).enumerate() {
                    let cid = child.id.clone();
                    let running = self.active_sessions.contains(&cid);
                    card = card.child(
                        div()
                            .id(SharedString::from(format!("out-sub-{idx}")))
                            .px(px(4.))
                            .py(px(2.))
                            .rounded(a.radius())
                            .hover(|st| st.bg(p.hover.gpui()))
                            .cursor_pointer()
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.select_session(cid.clone(), window, cx);
                            }))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Text::new(a, truncate_chars(&session_display_title(child), 46))
                                    .role(TextRole::Caption),
                            )
                            .child(
                                StatusIndicator::new(a, if running { "Running" } else { "Done" })
                                    .tone(if running {
                                        Tone::Success
                                    } else {
                                        Tone::Neutral
                                    }),
                            ),
                    );
                }
            }
        }

        card.into_any_element()
    }

    /// Renders end-of-turn `TurnChangesCard` (`Edited N files +X -Y` + `View changes` + `Undo`).
    pub fn render_turn_changes_card(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if self.active_session.diffs.is_empty() {
            return div().into_any_element();
        }
        let s = a.spatial();
        let count = self.active_session.diffs.len();
        let add: u64 = self.active_session.diffs.iter().map(|d| d.additions as u64).sum();
        let del: u64 = self.active_session.diffs.iter().map(|d| d.deletions as u64).sum();

        Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(
                        Text::new(a, format!("Edited {count} file{} (+{add} -{del})", if count == 1 { "" } else { "s" }))
                            .role(TextRole::Caption)
                            .medium(true),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Button::new(a, "turn-changes-view", "View changes")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.open_inspector_ext(InspectorTab::Review, window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "turn-changes-undo", "Undo")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.undo_last_turn(window, cx);
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// Renders `LiveTurnStatus` + `BackgroundMoveHint` (`Ctrl+B`) when active session is running.
    pub fn render_live_turn_status(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let Some(sid) = self.selected_session_id.as_deref() else {
            return div().into_any_element();
        };
        let running = self.active_sessions.contains(sid) || self.active_session.sending;
        if !running {
            return div().into_any_element();
        }
        let sid_bg = sid.to_owned();
        let p = a.palette();
        div()
            .w_full()
            .px(px(6.))
            .py(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().size(px(6.)).rounded_full().bg(p.success.gpui()))
                    .child(
                        Text::new(
                            a,
                            if self.active_session.sending {
                                "Sending prompt…"
                            } else {
                                "Agent working…"
                            },
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    ),
            )
            .child(
                Button::new(a, "btn-move-bg", "Move to background")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        let client = app.client.clone();
                        let s = sid_bg.clone();
                        app.runtime.spawn(async move {
                            let _ = client.session_background(&s).await;
                        });
                        app.status_banner = Some("Requested move to background.".into());
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}
