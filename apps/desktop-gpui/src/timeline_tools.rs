//! Wave 2 — Rich Session Timeline & `session-ui` Parity:
//! - Specialized renderers for all 17 RedCode tool kinds (`read`, `list`, `glob`, `grep`,
//!   `webfetch`, `websearch`, `subagent`, `execute`, `shell`, `edit`, `write`, `patch`,
//!   `question`, `ask_form`, `present_view`, `checkpoint`, `skill`)
//! - Floating collapsible `Outputs` summary card (`Outputs` / `Subagents` / `Sources`)
//! - End-of-turn `TurnChangesCard` (`Edited N files +X -Y` + `View changes` + `Undo`)
//! - `SessionAncestorTrail` breadcrumbs & `SessionRunningMenu` dropdown in Session Header
//! - Live bottom turn status with `Ctrl+B` move-to-background action.

use crate::app::RedcodeDesktop;
use crate::icons::{GhostMenuItem, RcIcon, ghost_chip_dropdown, icon_button};
use crate::state::{
    InspectorTab, ToolStep, session_ancestors, session_display_title, truncate_chars,
};
use redcode_app::session_ui::timeline::detail::{
    TIMELINE_PRESETS, TimelineCategory, TimelineDetail, TimelineExpansion, TimelinePlacement,
    TimelinePreset, timeline_preset,
};
use crate::engine::redact_sensitive_text;
use redcode_client::SessionInfo;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::ToolActivity,
    base::{
        Badge, Button, ButtonVariant, Card, CardPadding, CodeBlock, Eyebrow, StatusIndicator, Text,
        Tone,
    },
    gpui::{
        component::{
            Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
        },
        prelude::FluentBuilder as _,
        *,
    },
};

/// Redacts API keys, tokens, credentials, and secret assignments from tool inputs/outputs
/// via `redcode_app::util::redact` before rendering in the session timeline.
fn redact_tool_text(text: &str) -> String {
    redact_sensitive_text(text)
}

/// Resolves the active `timeline_detail` preference (`everything`, `detailed`,
/// `balanced`/`compact`, `quiet`, `text-only`) against `redcode_app::session_ui::timeline::detail`.
fn resolve_timeline_preset(timeline_detail: &str) -> &'static TimelinePreset {
    let canonical_id = match timeline_detail.trim().to_ascii_lowercase().as_str() {
        "everything" => "everything",
        "detailed" => "detailed",
        "balanced" | "compact" => "compact",
        "quiet" => "quiet",
        "text-only" | "text_only" | "textonly" => "text-only",
        _ => "compact",
    };

    let candidate = TIMELINE_PRESETS
        .iter()
        .find(|preset| preset.id == canonical_id)
        .unwrap_or(&TIMELINE_PRESETS[2]);

    timeline_preset(&candidate.value).unwrap_or(candidate)
}

fn tool_step_category(name_lower: &str) -> TimelineCategory {
    match name_lower {
        "shell" | "execute" | "bash" => TimelineCategory::Shell,
        "edit" | "write" | "patch" | "apply_patch" => TimelineCategory::Edit,
        "subagent" | "task" => TimelineCategory::Subagents,
        _ => TimelineCategory::Tools,
    }
}

fn tool_step_visibility(
    detail: &TimelineDetail,
    category: TimelineCategory,
) -> (TimelinePlacement, TimelineExpansion) {
    match category {
        TimelineCategory::Shell => (detail.shell.placement, detail.shell.details),
        TimelineCategory::Edit => (detail.edit.placement, detail.edit.details),
        TimelineCategory::Thinking => (detail.thinking.placement, detail.thinking.details),
        TimelineCategory::Subagents => (detail.subagents.placement, TimelineExpansion::Collapsed),
        TimelineCategory::Notices => (detail.notices.placement, TimelineExpansion::Collapsed),
        TimelineCategory::Tools => (detail.tools.placement, TimelineExpansion::Collapsed),
    }
}

/// Renders a specialized tool step row matching `packages/session-ui/src/tools/tool-renderer.tsx`
/// across all 17 built-in RedCode tool types, respecting `timeline_detail` visibility rules
/// and redacting sensitive secrets before display.
pub fn render_specialized_tool_step(
    app: &RedcodeDesktop,
    a: &Appearance,
    idx: usize,
    step: &ToolStep,
    desktop: &WeakEntity<RedcodeDesktop>,
) -> AnyElement {
    let p = a.palette();
    let s = a.spatial();
    let name_lower = step.name.to_lowercase();
    let is_error = matches!(step.status.as_str(), "error" | "failed");

    let preset = resolve_timeline_preset(&app.timeline_detail);
    let category = tool_step_category(&name_lower);
    let (placement, expansion) = tool_step_visibility(&preset.value, category);
    if placement == TimelinePlacement::Hidden && !is_error {
        return div().into_any_element();
    }

    let status_tone = match step.status.as_str() {
        "completed" => Tone::Success,
        "error" | "failed" => Tone::Danger,
        "running" | "pending" => Tone::Info,
        _ => Tone::Neutral,
    };
    let status_label = match step.status.as_str() {
        "completed" => "Completed",
        "error" | "failed" => "Failed",
        "running" => "Running",
        "pending" => "Pending",
        _ => "Done",
    };
    let dot_color = match step.status.as_str() {
        "completed" => p.success.gpui(),
        "error" | "failed" => p.danger.gpui(),
        "running" | "pending" => p.primary.gpui(),
        _ => p.muted.gpui(),
    };
    let raw_detail = step.detail.as_deref().unwrap_or_default();
    let detail = redact_tool_text(raw_detail);
    let was_redacted = !raw_detail.is_empty() && detail != raw_detail;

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
            "patch" | "apply_patch" => (RcIcon::Review, "Patched", Some(InspectorTab::Review)),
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
            let needle: String = detail.to_lowercase().chars().take(16).collect();
            app.sessions.iter().find(|s| {
                s.parent_id.as_deref() == Some(parent_id)
                    && !needle.is_empty()
                    && session_display_title(s).to_lowercase().contains(&needle)
            })
        })
    } else {
        None
    };

    let mut right = div().flex_none().flex().items_center().gap(px(4.));
    if was_redacted {
        right = right.child(
            Badge::new(
                a,
                SharedString::from(format!("tool-redacted-{idx}")),
                "Redacted",
            )
            .tone(Tone::Warning),
        );
    }
    if is_error {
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
            .on_click({
                let w = desktop.clone();
                move |_, window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.select_session(cid.clone(), window, cx);
                    });
                }
            }),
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
            .on_click({
                let w = desktop.clone();
                move |_, window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.open_inspector_ext(tab, window, cx);
                    });
                }
            }),
        );
    }

    let is_code_tool = matches!(
        name_lower.as_str(),
        "shell" | "bash" | "execute" | "edit" | "write" | "patch" | "apply_patch"
    );

    // Expanded / Detailed / Everything mode: full DS Card with ToolActivity and redacted preview.
    if expansion == TimelineExpansion::Expanded
        || (placement == TimelinePlacement::Separate && preset.id == "everything")
    {
        let mut card = Card::new(a)
            .id(SharedString::from(format!("tool-step-{idx}-{}", step.name)))
            .padding(CardPadding::Sm)
            .child(ToolActivity::new(a, step.name.clone(), status_label).tone(status_tone))
            .child(
                div()
                    .w_full()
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
                            .child(div().text_color(p.muted.gpui()).child(icon.render(px(12.))))
                            .child(Text::new(a, verb).role(TextRole::Caption).medium(true)),
                    )
                    .child(right),
            );

        if !detail.is_empty() {
            if is_code_tool {
                let lang = match name_lower.as_str() {
                    "shell" | "bash" => "shell",
                    "execute" => "code",
                    "patch" | "apply_patch" => "diff",
                    _ => "text",
                };
                card = card.child(
                    CodeBlock::new(
                        a,
                        SharedString::from(format!("tool-step-code-{idx}")),
                        detail,
                    )
                    .language(lang),
                );
            } else {
                card = card.child(Text::new(a, detail).role(TextRole::Caption).muted(true));
            }
        }
        return card.into_any_element();
    }

    // Separate + Collapsed mode (e.g. `detailed` preset for subagents): standalone DS card row.
    if placement == TimelinePlacement::Separate {
        return Card::new(a)
            .id(SharedString::from(format!("tool-step-{idx}-{}", step.name)))
            .padding(CardPadding::Sm)
            .child(
                div()
                    .w_full()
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
                            .child(StatusIndicator::new(a, verb).tone(status_tone))
                            .child(div().text_color(p.muted.gpui()).child(icon.render(px(12.))))
                            .when(!detail.is_empty(), |r| {
                                r.child(
                                    div().flex_1().min_w_0().overflow_hidden().child(
                                        Text::new(a, truncate_chars(&detail, 120))
                                            .role(if is_code_tool {
                                                TextRole::Code
                                            } else {
                                                TextRole::Caption
                                            })
                                            .muted(true),
                                    ),
                                )
                            }),
                    )
                    .child(right),
            )
            .into_any_element();
    }

    // Grouped / Compact mode: dense inline row with click-to-expand full input/output/diff.
    let step_expand_key = format!("tool-step:{}:{}", step.id, idx);
    let has_expandable_body = step.full_input.is_some() || step.full_output.is_some();
    let step_expanded = has_expandable_body && app.expanded_work.contains(&step_expand_key);
    let toggle_key = step_expand_key.clone();

    let mut row_container = div()
        .id(SharedString::from(format!("tool-step-{idx}-{}", step.name)))
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .w_full()
                .px(px(6.))
                .py(px(3.))
                .rounded(a.radius())
                .hover(|st| st.bg(p.hover.gpui()))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .when(has_expandable_body, |el| {
                    let w = desktop.clone();
                    el.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.toggle_work_expanded(toggle_key.clone(), cx);
                        });
                    })
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().size(px(5.)).flex_none().rounded_full().bg(dot_color))
                        .child(div().text_color(p.muted.gpui()).child(icon.render(px(12.))))
                        .child(Text::new(a, verb).role(TextRole::Caption).medium(true))
                        .when(verb == "Tool", |r| {
                            r.child(Text::new(a, step.name.clone()).role(TextRole::Code))
                        })
                        .when(!detail.is_empty(), |r| {
                            r.child(
                                div().flex_1().min_w_0().overflow_hidden().child(
                                    Text::new(a, truncate_chars(&detail, 64))
                                        .role(if is_code_tool {
                                            TextRole::Code
                                        } else {
                                            TextRole::Caption
                                        })
                                        .muted(true),
                                ),
                            )
                        })
                        .when(has_expandable_body, |r| {
                            r.child(
                                Text::new(a, if step_expanded { "⌃" } else { "⌄" })
                                    .role(TextRole::Caption)
                                    .muted(true),
                            )
                        }),
                )
                .child(right),
        );

    if step_expanded {
        let mut details_col = div()
            .w_full()
            .ml(px(14.))
            .pl(s.inset_sm())
            .py(px(4.))
            .border_l_2()
            .border_color(p.border.gpui())
            .flex()
            .flex_col()
            .gap(px(6.));
        if let Some(ref input_txt) = step.full_input {
            let copy_in = input_txt.clone();
            details_col = details_col.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Text::new(a, "Input").role(TextRole::Caption).muted(true))
                            .child(icon_button(
                                a,
                                SharedString::from(format!("tool-in-cp-{idx}")),
                                RcIcon::Copy,
                                "Copy tool input",
                                false,
                                false,
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(copy_in.clone()));
                                },
                            )),
                    )
                    .child(
                        CodeBlock::new(
                            a,
                            SharedString::from(format!("tool-in-code-{idx}")),
                            input_txt.clone(),
                        )
                        .language("json"),
                    ),
            );
        }
        if let Some(ref out_txt) = step.full_output {
            let copy_out = out_txt.clone();
            let lang = match name_lower.as_str() {
                "edit" | "write" | "patch" | "apply_patch" => "diff",
                "shell" | "bash" => "shell",
                _ => "text",
            };
            details_col = details_col.child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Text::new(a, "Output").role(TextRole::Caption).muted(true))
                            .child(icon_button(
                                a,
                                SharedString::from(format!("tool-out-cp-{idx}")),
                                RcIcon::Copy,
                                "Copy tool output",
                                false,
                                false,
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        copy_out.clone(),
                                    ));
                                },
                            )),
                    )
                    .child(
                        CodeBlock::new(
                            a,
                            SharedString::from(format!("tool-out-code-{idx}")),
                            out_txt.clone(),
                        )
                        .language(lang),
                    ),
            );
        }
        row_container = row_container.child(details_col);
    }

    row_container.into_any_element()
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
        desktop: &WeakEntity<Self>,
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
        let total_add: u64 = self
            .active_session
            .diffs
            .iter()
            .map(|d| d.additions as u64)
            .sum();
        let total_del: u64 = self
            .active_session
            .diffs
            .iter()
            .map(|d| d.deletions as u64)
            .sum();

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

        let mut card = Card::new(a)
            .id("outputs-summary-card")
            .padding(CardPadding::Sm)
            .child(
                KitButton::new("outputs-card-toggle")
                    .ghost()
                    .compact()
                    .with_size(Size::XSmall)
                    .aria_expanded(self.outputs_card_expanded)
                    .accessibility_label("Toggle outputs summary")
                    .w_full()
                    .h(px(26.))
                    .px(px(4.))
                    .rounded(a.radius())
                    .on_click({
                        let w = desktop.clone();
                        move |_, _, cx| {
                            let _ = w.update(cx, |app, cx| {
                                app.outputs_card_expanded = !app.outputs_card_expanded;
                                cx.notify();
                            });
                        }
                    })
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        Text::new(a, "Outputs")
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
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
                    ),
            );

        if self.outputs_card_expanded {
            if diffs_count > 0 {
                card = card.child(Eyebrow::new(a, "Modified Files"));
                for (idx, d) in self.active_session.diffs.iter().take(5).enumerate() {
                    let fname = d.file.clone();
                    card = card.child(
                        KitButton::new(SharedString::from(format!("out-diff-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .accessibility_label(format!("Inspect diff for {}", d.file))
                            .w_full()
                            .h(px(24.))
                            .px(px(6.))
                            .rounded(a.radius())
                            .on_click({
                                let w = desktop.clone();
                                move |_, window, cx| {
                                    let _ = w.update(cx, |app, cx| {
                                        app.active_session.selected_diff_file = Some(fname.clone());
                                        app.open_inspector_ext(InspectorTab::Review, window, cx);
                                    });
                                }
                            })
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div().flex_1().min_w_0().overflow_hidden().child(
                                            Text::new(a, truncate_chars(&d.file, 54))
                                                .role(TextRole::Code),
                                        ),
                                    )
                                    .child(
                                        Text::new(a, format!("+{} -{}", d.additions, d.deletions))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            ),
                    );
                }
            }
            if !children.is_empty() {
                card = card.child(Eyebrow::new(a, "Subagents"));
                for (idx, child) in children.iter().take(5).enumerate() {
                    let cid = child.id.clone();
                    let running = self.active_sessions.contains(&cid);
                    let child_title = session_display_title(child);
                    card = card.child(
                        KitButton::new(SharedString::from(format!("out-sub-{idx}")))
                            .ghost()
                            .compact()
                            .with_size(Size::XSmall)
                            .accessibility_label(format!("Open subagent {child_title}"))
                            .w_full()
                            .h(px(24.))
                            .px(px(6.))
                            .rounded(a.radius())
                            .on_click({
                                let w = desktop.clone();
                                move |_, window, cx| {
                                    let _ = w.update(cx, |app, cx| {
                                        app.select_session(cid.clone(), window, cx);
                                    });
                                }
                            })
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div().flex_1().min_w_0().overflow_hidden().child(
                                            Text::new(a, truncate_chars(&child_title, 46))
                                                .role(TextRole::Caption),
                                        ),
                                    )
                                    .child(
                                        StatusIndicator::new(
                                            a,
                                            if running { "Running" } else { "Done" },
                                        )
                                        .tone(if running {
                                            Tone::Success
                                        } else {
                                            Tone::Neutral
                                        }),
                                    ),
                            ),
                    );
                }
            }
        }

        card.into_any_element()
    }

    /// Renders end-of-turn `TurnChangesCard` (`Edited N files +X -Y` + `View changes` + `Undo`).
    pub fn render_turn_changes_card(
        &self,
        a: &Appearance,
        desktop: &WeakEntity<Self>,
    ) -> AnyElement {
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
                                    .on_click({
                                        let w = desktop.clone();
                                        move |_, window, cx| {
                                            let _ = w.update(cx, |app, cx| {
                                                app.open_inspector_ext(
                                                    InspectorTab::Review,
                                                    window,
                                                    cx,
                                                );
                                            });
                                        }
                                    }),
                            )
                            .child(
                                Button::new(a, "turn-changes-undo", "Undo")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click({
                                        let w = desktop.clone();
                                        move |_, window, cx| {
                                            let _ = w.update(cx, |app, cx| {
                                                app.undo_last_turn(window, cx);
                                            });
                                        }
                                    }),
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
        div()
            .w_full()
            .px(px(6.))
            .py(px(4.))
            .flex()
            .items_center()
            .justify_between()
            .child(
                StatusIndicator::new(
                    a,
                    if self.active_session.sending {
                        "Sending prompt…"
                    } else {
                        "Agent working…"
                    },
                )
                .tone(Tone::Success),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn redacts_api_keys_and_tokens_in_tool_text() {
        let raw_shell = "curl -H \"Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.signaturevalue123456\" https://user:secretpass@api.example.com/v1?api_key=sk-1234567890abcdefghijklmno";
        let scrubbed = redact_tool_text(raw_shell);
        assert!(!scrubbed.contains("sk-1234567890abcdefghijklmno"));
        assert!(!scrubbed.contains("secretpass"));
        assert!(scrubbed.contains("[redacted:"));

        let raw_gh = "export GITHUB_TOKEN=ghp_1234567890abcdef1234567890abcdef1234";
        let scrubbed_gh = redact_tool_text(raw_gh);
        assert!(!scrubbed_gh.contains("ghp_1234567890abcdef1234567890abcdef1234"));
        assert!(scrubbed_gh.contains("[redacted:github-token]"));

        assert_eq!(redact_tool_text("cargo test --workspace"), "cargo test --workspace");
    }

    #[::core::prelude::v1::test]
    fn resolves_timeline_detail_presets_and_tool_visibility() {
        let everything = resolve_timeline_preset("everything");
        assert_eq!(everything.id, "everything");
        assert_eq!(
            tool_step_visibility(&everything.value, TimelineCategory::Shell),
            (TimelinePlacement::Separate, TimelineExpansion::Expanded)
        );
        assert_eq!(
            tool_step_visibility(&everything.value, TimelineCategory::Tools),
            (TimelinePlacement::Separate, TimelineExpansion::Collapsed)
        );

        let detailed = resolve_timeline_preset("detailed");
        assert_eq!(detailed.id, "detailed");
        assert_eq!(
            tool_step_visibility(&detailed.value, TimelineCategory::Edit),
            (TimelinePlacement::Separate, TimelineExpansion::Expanded)
        );
        assert_eq!(
            tool_step_visibility(&detailed.value, TimelineCategory::Tools),
            (TimelinePlacement::Grouped, TimelineExpansion::Collapsed)
        );

        let balanced = resolve_timeline_preset("balanced");
        assert_eq!(balanced.id, "compact");
        assert_eq!(
            tool_step_visibility(&balanced.value, TimelineCategory::Shell),
            (TimelinePlacement::Grouped, TimelineExpansion::Collapsed)
        );

        let quiet = resolve_timeline_preset("quiet");
        assert_eq!(quiet.id, "quiet");
        assert_eq!(
            tool_step_visibility(&quiet.value, TimelineCategory::Shell).0,
            TimelinePlacement::Hidden
        );
        assert_eq!(
            tool_step_visibility(&quiet.value, TimelineCategory::Edit).0,
            TimelinePlacement::Grouped
        );

        let text_only = resolve_timeline_preset("text-only");
        assert_eq!(text_only.id, "text-only");
        assert_eq!(
            tool_step_visibility(&text_only.value, TimelineCategory::Edit).0,
            TimelinePlacement::Hidden
        );
    }
}
