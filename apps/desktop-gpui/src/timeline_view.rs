//! Milestone 4 — Canonical Rich Session Timeline renderer & case-insensitive search matcher.
//!
//! Renders all 11 `CanonicalTimelineEntry` variants exclusively through
//! `@reddb-io/design-system` (`reddb_design_system_gpui`) components and palette tokens,
//! with zero hardcoded colors and zero hand-rolled clickable divs.

use crate::app::RedcodeDesktop;
use crate::icons::{RcIcon, icon_button};
use crate::markdown::render_markdown_body_streaming;
use crate::state::{InspectorTab, ToolStep, truncate_chars};
use crate::timeline_projection::{CanonicalTimelineEntry, format_retry_countdown};
use crate::timeline_tools::render_specialized_tool_step;
use redcode_client::SessionInfo;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    base::{
        Alert, Badge, Button, ButtonVariant, Card, CardPadding, CodeBlock, StatusIndicator, Text,
        Tone,
    },
    gpui::{
        component::{
            Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
            input::Textarea,
        },
        prelude::FluentBuilder as _,
        *,
    },
};

fn work_summary_matches(summary: &str, steps: &[ToolStep], needle_lc: &str) -> bool {
    summary.to_lowercase().contains(needle_lc)
        || steps.iter().any(|step| {
            step.name.to_lowercase().contains(needle_lc)
                || step
                    .detail
                    .as_deref()
                    .is_some_and(|d| d.to_lowercase().contains(needle_lc))
        })
}

/// Case-insensitive search matcher across all 11 `CanonicalTimelineEntry` variants.
pub fn canonical_entry_matches(entry: &CanonicalTimelineEntry, needle: &str) -> bool {
    let q = needle.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    match entry {
        CanonicalTimelineEntry::User { text, .. } => text.to_lowercase().contains(&q),
        CanonicalTimelineEntry::Shell {
            command,
            status,
            output,
            ..
        } => {
            command.to_lowercase().contains(&q)
                || status.to_lowercase().contains(&q)
                || output
                    .as_deref()
                    .is_some_and(|o| o.to_lowercase().contains(&q))
        }
        CanonicalTimelineEntry::Notice {
            kind,
            title,
            detail,
            ..
        } => {
            kind.to_lowercase().contains(&q)
                || title.to_lowercase().contains(&q)
                || detail.to_lowercase().contains(&q)
        }
        CanonicalTimelineEntry::TurnDivider { .. } => false,
        CanonicalTimelineEntry::Thinking { text, .. } => text.to_lowercase().contains(&q),
        CanonicalTimelineEntry::WorkSummary { summary, steps, .. } => {
            work_summary_matches(summary, steps, &q)
        }
        CanonicalTimelineEntry::AssistantReply { text, footer, .. } => {
            text.to_lowercase().contains(&q) || footer.to_lowercase().contains(&q)
        }
        CanonicalTimelineEntry::Error { text, .. } => text.to_lowercase().contains(&q),
        CanonicalTimelineEntry::Retry {
            message,
            action_title,
            action_label,
            ..
        } => {
            message.to_lowercase().contains(&q)
                || action_title
                    .as_deref()
                    .is_some_and(|t| t.to_lowercase().contains(&q))
                || action_label
                    .as_deref()
                    .is_some_and(|l| l.to_lowercase().contains(&q))
        }
        CanonicalTimelineEntry::Compaction {
            status,
            reason,
            summary,
            ..
        } => {
            status.to_lowercase().contains(&q)
                || reason.to_lowercase().contains(&q)
                || summary.to_lowercase().contains(&q)
        }
        CanonicalTimelineEntry::TurnChanges { files, .. } => {
            files.iter().any(|f| f.to_lowercase().contains(&q))
        }
    }
}

fn truncate_multiline_output(output: &str, max_lines: usize, max_chars: usize) -> String {
    let lines: Vec<&str> = output.lines().take(max_lines).collect();
    let had_more_lines = output.lines().count() > max_lines;
    let joined = lines.join("\n");
    if joined.chars().count() <= max_chars && !had_more_lines {
        return joined;
    }
    let mut out: String = joined.chars().take(max_chars).collect();
    out.push_str("\n…");
    out
}

fn notice_kind_badge(kind: &str) -> (&'static str, Tone) {
    match kind.trim().to_ascii_lowercase().as_str() {
        "agent" | "agent-switched" | "agent_switched" => ("Agent", Tone::Info),
        "model" | "model-switched" | "model_switched" => ("Model", Tone::Info),
        "workspace" | "location" | "location-switched" | "location_switched" => {
            ("Workspace", Tone::Neutral)
        }
        "skill" => ("Skill", Tone::Success),
        "system" | "synthetic" => ("System", Tone::Neutral),
        _ => ("Notice", Tone::Neutral),
    }
}

fn compaction_status_badge(status: &str) -> (&'static str, Tone) {
    match status.trim().to_ascii_lowercase().as_str() {
        "running" | "compacting" | "in_progress" | "in-progress" => ("Compacting…", Tone::Info),
        "completed" | "compacted" | "done" | "succeeded" => ("Compacted", Tone::Success),
        "failed" | "error" => ("Compaction Failed", Tone::Danger),
        "queued" | "pending" => ("Compaction Queued", Tone::Neutral),
        _ => ("Compaction", Tone::Neutral),
    }
}

pub(crate) fn canonical_entry_key(entry: &CanonicalTimelineEntry) -> String {
    match entry {
        CanonicalTimelineEntry::User { id, .. } => format!("user-{id}"),
        CanonicalTimelineEntry::Shell { id, .. } => format!("shell-{id}"),
        CanonicalTimelineEntry::Notice { id, .. } => format!("notice-{id}"),
        CanonicalTimelineEntry::TurnDivider { id } => format!("divider-{id}"),
        CanonicalTimelineEntry::Thinking { id, .. } => format!("thinking-{id}"),
        CanonicalTimelineEntry::WorkSummary { id, .. } => format!("work-{id}"),
        CanonicalTimelineEntry::AssistantReply { id, .. } => format!("reply-{id}"),
        CanonicalTimelineEntry::Error { id, .. } => format!("error-{id}"),
        CanonicalTimelineEntry::Retry { id, .. } => format!("retry-{id}"),
        CanonicalTimelineEntry::Compaction { id, .. } => format!("compaction-{id}"),
        CanonicalTimelineEntry::TurnChanges { id, .. } => format!("changes-{id}"),
    }
}

/// Renders any of the 11 `CanonicalTimelineEntry` variants with canonical DS controls and
/// applies a stable entry ID plus active search match highlight when `is_active_match` is true.
#[allow(clippy::too_many_arguments)]
pub fn render_canonical_timeline_entry(
    app: &RedcodeDesktop,
    session: &SessionInfo,
    a: &Appearance,
    entry: CanonicalTimelineEntry,
    search_needle: &str,
    is_active_match: bool,
    is_streaming: bool,
    now_ms: u64,
    desktop: &WeakEntity<RedcodeDesktop>,
) -> AnyElement {
    let p = a.palette();
    let s = a.spatial();
    let needle_lc = search_needle.trim().to_lowercase();
    let entry_id = SharedString::from(format!("tl-entry-{}", canonical_entry_key(&entry)));

    let inner: AnyElement = match entry {
        CanonicalTimelineEntry::User {
            id,
            text,
            attachments,
            comments,
        } => {
            let sid_rev = session.id.clone();
            let mid_rev = id.clone();
            let txt_rev = text.clone();
            let txt_copy = text.clone();
            let has_chips = !attachments.is_empty() || !comments.is_empty();
            let mut chips_row = div().pl(px(16.)).flex().flex_wrap().gap(px(4.));
            for (idx, att) in attachments.iter().enumerate() {
                chips_row = chips_row.child(
                    Badge::new(
                        a,
                        SharedString::from(format!("u-att-{id}-{idx}")),
                        format!("📎 {}", truncate_chars(att, 36)),
                    )
                    .tone(Tone::Neutral),
                );
            }
            for (idx, cmt) in comments.iter().enumerate() {
                chips_row = chips_row.child(
                    Badge::new(
                        a,
                        SharedString::from(format!("u-cmt-{id}-{idx}")),
                        format!("💬 {}", truncate_chars(cmt, 44)),
                    )
                    .tone(Tone::Info),
                );
            }
            div()
                .w_full()
                .py(px(2.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .when(has_chips, |col| col.child(chips_row))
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
                                {
                                    let w = desktop.clone();
                                    move |_, window, cx| {
                                        let _ = w.update(cx, |app, cx| {
                                            app.revert_to_message(
                                                sid_rev.clone(),
                                                mid_rev.clone(),
                                                txt_rev.clone(),
                                                window,
                                                cx,
                                            );
                                        });
                                    }
                                },
                            ))
                        })
                        .child(icon_button(
                            a,
                            SharedString::from(format!("usr-fork-{id}")),
                            RcIcon::BranchOut,
                            "Fork session from here",
                            false,
                            false,
                            {
                                let w = desktop.clone();
                                let mid_fork = id.clone();
                                move |_, window, cx| {
                                    let _ = w.update(cx, |app, cx| {
                                        app.fork_active_session_before(
                                            Some(mid_fork.clone()),
                                            window,
                                            cx,
                                        );
                                    });
                                }
                            },
                        ))
                        .child(icon_button(
                            a,
                            SharedString::from(format!("usr-copy-{id}")),
                            RcIcon::Copy,
                            "Copy prompt",
                            false,
                            false,
                            {
                                let w = desktop.clone();
                                move |_, _, cx| {
                                    let _ = w.update(cx, |app, cx| {
                                        app.copy_text(txt_copy.clone(), "Prompt", cx);
                                    });
                                }
                            },
                        )),
                )
                .into_any_element()
        }

        CanonicalTimelineEntry::Shell {
            id,
            command,
            status,
            exit_code,
            output,
        } => {
            let status_lc = status.trim().to_ascii_lowercase();
            let (status_label, status_tone) = if matches!(
                status_lc.as_str(),
                "running" | "pending" | "starting"
            ) {
                ("Running", Tone::Info)
            } else if exit_code.is_some_and(|code| code != 0)
                || matches!(status_lc.as_str(), "failed" | "error" | "killed")
            {
                ("Failed", Tone::Danger)
            } else if exit_code == Some(0)
                || matches!(status_lc.as_str(), "completed" | "exited" | "succeeded")
            {
                ("Completed", Tone::Success)
            } else {
                ("Shell", Tone::Neutral)
            };

            let shell_key = format!("shell:{id}");
            let output_str = output.as_deref().unwrap_or("");
            let line_count = output_str.lines().count();
            let is_long = line_count > 6 || output_str.chars().count() > 360;
            let output_matches_search =
                !needle_lc.is_empty() && output_str.to_lowercase().contains(&needle_lc);
            let expanded = app.expanded_work.contains(&shell_key) || output_matches_search;

            let mut header = div()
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
                        .text_color(p.muted.gpui())
                        .child(RcIcon::Terminal.render(px(13.)))
                        .child(
                            div().flex_1().min_w_0().child(
                                Text::new(a, format!("$ {}", truncate_chars(&command, 120)))
                                    .role(TextRole::Code)
                                    .medium(true),
                            ),
                        ),
                );

            let mut meta = div().flex().items_center().gap(px(6.)).child(
                Badge::new(
                    a,
                    SharedString::from(format!("shell-status-{id}")),
                    status_label,
                )
                .tone(status_tone),
            );

            if let Some(code) = exit_code {
                meta = meta.child(
                    Badge::new(
                        a,
                        SharedString::from(format!("shell-exit-{id}")),
                        format!("exit {code}"),
                    )
                    .tone(if code == 0 {
                        Tone::Success
                    } else {
                        Tone::Danger
                    }),
                );
            }

            if !output_str.trim().is_empty() && is_long {
                meta = meta.child(
                    KitButton::new(SharedString::from(format!("shell-toggle-{id}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .h(px(22.))
                        .px(px(6.))
                        .rounded(a.radius())
                        .aria_expanded(expanded)
                        .on_click({
                            let w = desktop.clone();
                            move |_, _, cx| {
                                let _ = w.update(cx, |app, cx| {
                                    app.toggle_work_expanded(shell_key.clone(), cx);
                                });
                            }
                        })
                        .child(
                            Text::new(
                                a,
                                if expanded {
                                    "Collapse output".to_owned()
                                } else {
                                    format!("Expand ({line_count} lines)")
                                },
                            )
                            .role(TextRole::Caption)
                            .muted(true),
                        ),
                );
            }

            header = header.child(meta);

            let mut card = Card::new(a)
                .id(SharedString::from(format!("shell-card-{id}")))
                .padding(CardPadding::Sm)
                .child(header);

            if !output_str.trim().is_empty() {
                let rendered_output = if expanded || !is_long {
                    truncate_multiline_output(output_str, 200, 8_000)
                } else {
                    truncate_multiline_output(output_str, 6, 360)
                };
                card = card.child(
                    CodeBlock::new(
                        a,
                        SharedString::from(format!("shell-out-{id}")),
                        rendered_output,
                    )
                    .language("shell"),
                );
            }

            card.into_any_element()
        }

        CanonicalTimelineEntry::Notice {
            id,
            kind,
            title,
            detail,
            restricted,
        } => {
            let has_detail = !detail.trim().is_empty();
            if restricted {
                let mut alert = Alert::new(
                    a,
                    SharedString::from(format!("notice-alert-{id}")),
                    if has_detail { detail } else { title.clone() },
                )
                .tone(Tone::Warning);
                if has_detail && !title.trim().is_empty() {
                    alert = alert.title(title);
                }
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("notice-withheld-{id}")),
                                    "Withheld",
                                )
                                .tone(Tone::Warning),
                            )
                            .when(!kind.trim().is_empty(), |row| {
                                row.child(
                                    Text::new(a, kind)
                                        .role(TextRole::Caption)
                                        .muted(true),
                                )
                            }),
                    )
                    .child(alert)
                    .into_any_element()
            } else {
                let (badge_label, badge_tone) = notice_kind_badge(&kind);
                let caption = match (!title.trim().is_empty(), has_detail) {
                    (true, true) if detail != title => format!("{title} · {detail}"),
                    (true, _) => title,
                    (false, true) => detail,
                    (false, false) => String::new(),
                };
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(s.gap_sm())
                    .child(
                        Badge::new(
                            a,
                            SharedString::from(format!("notice-kind-{id}")),
                            badge_label,
                        )
                        .tone(badge_tone),
                    )
                    .when(!caption.is_empty(), |row| {
                        row.child(
                            div().flex_1().min_w_0().child(
                                Text::new(a, caption)
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                        )
                    })
                    .into_any_element()
            }
        }

        CanonicalTimelineEntry::TurnDivider { id } => div()
            .id(SharedString::from(format!("turn-divider-{id}")))
            .w_full()
            .my(px(4.))
            .h(px(1.))
            .bg(p.border.gpui())
            .into_any_element(),

        CanonicalTimelineEntry::Thinking { id, text, active } => {
            let think_key = format!("think:{id}");
            let search_matched =
                !needle_lc.is_empty() && text.to_lowercase().contains(&needle_lc);
            let expanded = app.expanded_work.contains(&think_key) || search_matched;

            let header_label = if active {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(StatusIndicator::new(a, "Thinking…").tone(Tone::Info))
                    .child(
                        Text::new(a, if expanded { "⌃" } else { "⌄" })
                            .role(TextRole::Caption)
                            .muted(true),
                    )
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        Text::new(a, "Thought process")
                            .role(TextRole::Caption)
                            .medium(true)
                            .muted(true),
                    )
                    .child(
                        Text::new(a, if expanded { "⌃" } else { "⌄" })
                            .role(TextRole::Caption)
                            .muted(true),
                    )
            };

            let mut col = div().w_full().flex().flex_col().gap(px(3.)).child(
                div().flex().items_center().child(
                    KitButton::new(SharedString::from(format!("think-btn-{id}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .h(px(20.))
                        .px(px(2.))
                        .rounded(a.radius())
                        .aria_expanded(expanded)
                        .on_click({
                            let w = desktop.clone();
                            move |_, _, cx| {
                                let _ = w.update(cx, |app, cx| {
                                    app.toggle_work_expanded(think_key.clone(), cx);
                                });
                            }
                        })
                        .child(header_label),
                ),
            );

            if expanded && !text.trim().is_empty() {
                col = col.child(
                    div()
                        .w_full()
                        .pl(s.inset_sm())
                        .py(px(2.))
                        .border_l_2()
                        .border_color(p.border.gpui())
                        .child(Text::new(a, text).role(TextRole::Caption).muted(true)),
                );
            }

            col.into_any_element()
        }

        CanonicalTimelineEntry::WorkSummary {
            id,
            summary,
            failed_count,
            steps,
        } => {
            let search_matched_work =
                !needle_lc.is_empty() && work_summary_matches(&summary, &steps, &needle_lc);
            let expanded = app.expanded_work.contains(&id) || search_matched_work;
            let toggle_id = id.clone();

            let mut work_col = div().w_full().flex().flex_col().gap(px(3.)).child(
                div().flex().items_center().child(
                    KitButton::new(SharedString::from(format!("work-{id}")))
                        .ghost()
                        .compact()
                        .with_size(Size::XSmall)
                        .h(px(20.))
                        .px(px(2.))
                        .rounded(a.radius())
                        .aria_expanded(expanded)
                        .on_click({
                            let w = desktop.clone();
                            move |_, _, cx| {
                                let _ = w.update(cx, |app, cx| {
                                    app.toggle_work_expanded(toggle_id.clone(), cx);
                                });
                            }
                        })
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
                        app, a, s_idx, step, desktop,
                    ));
                }
                work_col = work_col.child(step_list);
            }

            work_col.into_any_element()
        }

        CanonicalTimelineEntry::AssistantReply { id, text, footer } => {
            let is_selecting = app.selectable_message_id.as_deref() == Some(id.as_str());
            let rendered_body = if is_selecting {
                div()
                    .w_full()
                    .rounded(a.panel_radius())
                    .border_1()
                    .border_color(p.primary.gpui())
                    .bg(p.sunken.gpui())
                    .p(px(6.))
                    .child(Textarea::new(&app.selectable_message_input).appearance(false))
                    .into_any_element()
            } else {
                render_markdown_body_streaming(a, &id, &text, is_streaming)
            };
            let copy_txt = text.clone();
            let select_txt = text.clone();
            let select_id = id.clone();
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(rendered_body)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(icon_button(
                            a,
                            SharedString::from(format!("ast-copy-{id}")),
                            RcIcon::Copy,
                            "Copy response",
                            false,
                            false,
                            {
                                let w = desktop.clone();
                                move |_, _, cx| {
                                    let _ = w.update(cx, |app, cx| {
                                        app.copy_text(copy_txt.clone(), "Assistant response", cx);
                                    });
                                }
                            },
                        ))
                        .child(
                            KitButton::new(SharedString::from(format!("ast-select-{id}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .h(px(20.))
                                .px(px(5.))
                                .rounded(a.radius())
                                .when(is_selecting, |b| b.bg(p.selected.gpui()))
                                .on_click({
                                    let w = desktop.clone();
                                    move |_, window, cx| {
                                        let _ = w.update(cx, |app, cx| {
                                            app.toggle_selectable_message(
                                                select_id.clone(),
                                                select_txt.clone(),
                                                window,
                                                cx,
                                            );
                                        });
                                    }
                                })
                                .child(
                                    Text::new(a, if is_selecting { "Done" } else { "Select" })
                                        .role(TextRole::Caption)
                                        .muted(!is_selecting),
                                ),
                        )
                        .when(!footer.trim().is_empty(), |row| {
                            row.child(
                                Text::new(a, footer)
                                    .role(TextRole::Caption)
                                    .muted(true),
                            )
                        }),
                )
                .into_any_element()
        }

        CanonicalTimelineEntry::Error { id, text } => Alert::new(
            a,
            SharedString::from(format!("timeline-error-{id}")),
            text,
        )
        .tone(Tone::Danger)
        .into_any_element(),

        CanonicalTimelineEntry::Retry {
            id,
            attempt,
            message,
            next_ms,
            action_title,
            action_label,
            action_link,
        } => {
            let countdown = format_retry_countdown(next_ms, now_ms);
            let retry_msg = format!("Attempt #{attempt} · {message}");
            let mut alert = Alert::new(
                a,
                SharedString::from(format!("timeline-retry-{id}")),
                retry_msg,
            )
            .tone(Tone::Warning);
            if let Some(title) = action_title.as_deref().filter(|t| !t.trim().is_empty()) {
                alert = alert.title(title.to_owned());
            }

            let mut meta_row = div().flex().items_center().flex_wrap().gap(s.gap_sm());
            let mut has_meta = false;

            if let Some(cd_label) = countdown {
                has_meta = true;
                meta_row = meta_row.child(
                    Badge::new(
                        a,
                        SharedString::from(format!("timeline-retry-countdown-{id}")),
                        cd_label,
                    )
                    .tone(Tone::Warning),
                );
            }

            if let Some(link) = action_link.as_deref().filter(|u| !u.trim().is_empty()) {
                has_meta = true;
                let url = link.to_owned();
                let label = action_label
                    .as_deref()
                    .filter(|l| !l.trim().is_empty())
                    .unwrap_or("Open details")
                    .to_owned();
                meta_row = meta_row.child(
                    Button::new(
                        a,
                        SharedString::from(format!("timeline-retry-action-{id}")),
                        label,
                    )
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(move |_, _, cx| {
                        cx.open_url(&url);
                    }),
                );
            }

            let mut col = div().w_full().flex().flex_col().gap(px(6.)).child(alert);
            if has_meta {
                col = col.child(meta_row);
            }
            col.into_any_element()
        }

        CanonicalTimelineEntry::Compaction {
            id,
            status,
            reason,
            summary,
        } => {
            let (badge_label, badge_tone) = compaction_status_badge(&status);
            let header = div()
                .w_full()
                .flex()
                .items_center()
                .gap(s.gap_sm())
                .child(
                    Badge::new(
                        a,
                        SharedString::from(format!("compaction-badge-{id}")),
                        badge_label,
                    )
                    .tone(badge_tone),
                )
                .when(!reason.trim().is_empty(), |row| {
                    row.child(
                        Text::new(a, reason)
                            .role(TextRole::Caption)
                            .muted(true),
                    )
                });

            let mut card = Card::new(a)
                .id(SharedString::from(format!("compaction-card-{id}")))
                .padding(CardPadding::Sm)
                .child(header);

            if !summary.trim().is_empty() {
                card = card.child(
                    Text::new(a, summary)
                        .role(TextRole::Caption)
                        .muted(true),
                );
            }

            card.into_any_element()
        }

        CanonicalTimelineEntry::TurnChanges { id, files } => {
            let count = files.len();
            let label = format!(
                "{count} {} edited · Open Review",
                if count == 1 { "file" } else { "files" }
            );
            let preview: String = files
                .iter()
                .take(3)
                .map(|f| truncate_chars(f, 32))
                .collect::<Vec<_>>()
                .join(", ");

            div()
                .w_full()
                .flex()
                .items_center()
                .flex_wrap()
                .gap(s.gap_sm())
                .child(
                    KitButton::new(SharedString::from(format!("turn-changes-{id}")))
                        .outline()
                        .compact()
                        .with_size(Size::XSmall)
                        .h(px(26.))
                        .px(px(8.))
                        .rounded(a.radius())
                        .text_color(p.ink.gpui())
                        .on_click({
                            let w = desktop.clone();
                            move |_, window, cx| {
                                let _ = w.update(cx, |app, cx| {
                                    app.open_inspector_ext(InspectorTab::Review, window, cx);
                                });
                            }
                        })
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(RcIcon::Review.render(px(13.)))
                                .child(
                                    Text::new(a, label)
                                        .role(TextRole::Caption)
                                        .medium(true),
                                ),
                        ),
                )
                .when(!preview.is_empty(), |row| {
                    let suffix = if count > 3 {
                        format!("{preview}, +{} more", count - 3)
                    } else {
                        preview
                    };
                    row.child(
                        Text::new(a, suffix)
                            .role(TextRole::Caption)
                            .muted(true),
                    )
                })
                .into_any_element()
        }
    };

    div()
        .id(entry_id)
        .w_full()
        .when(is_active_match, |row| {
            row.rounded(a.radius())
                .bg(p.selected.gpui())
                .border_1()
                .border_l_2()
                .border_color(p.primary.gpui())
                .px(s.inset_sm())
                .py(px(6.))
        })
        .child(inner)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn canonical_entry_matches_all_eleven_variants_case_insensitively() {
        let user = CanonicalTimelineEntry::User {
            id: "u1".into(),
            text: "Refactor Cargo Workspace".into(),
            attachments: Vec::new(),
            comments: Vec::new(),
        };
        assert!(canonical_entry_matches(&user, "cargo"));
        assert!(!canonical_entry_matches(&user, "python"));

        let shell = CanonicalTimelineEntry::Shell {
            id: "s1".into(),
            command: "cargo test --offline".into(),
            status: "completed".into(),
            exit_code: Some(0),
            output: Some("test result: ok. 42 passed".into()),
        };
        assert!(canonical_entry_matches(&shell, "OFFLINE"));
        assert!(canonical_entry_matches(&shell, "42 PASSED"));
        assert!(!canonical_entry_matches(&shell, "segfault"));

        let notice = CanonicalTimelineEntry::Notice {
            id: "n1".into(),
            kind: "restricted".into(),
            title: "Secret Withheld".into(),
            detail: "API key redacted from prompt".into(),
            restricted: true,
        };
        assert!(canonical_entry_matches(&notice, "withheld"));
        assert!(canonical_entry_matches(&notice, "REDACTED"));
        assert!(!canonical_entry_matches(&notice, "unrelated"));

        let divider = CanonicalTimelineEntry::TurnDivider { id: "d1".into() };
        assert!(!canonical_entry_matches(&divider, "d1"));
        assert!(canonical_entry_matches(&divider, ""));

        let thinking = CanonicalTimelineEntry::Thinking {
            id: "t1".into(),
            text: "Evaluating AST ownership graph".into(),
            active: true,
        };
        assert!(canonical_entry_matches(&thinking, "OWNERSHIP"));
        assert!(!canonical_entry_matches(&thinking, "css"));

        let work = CanonicalTimelineEntry::WorkSummary {
            id: "w1".into(),
            summary: "Worked · 2 steps".into(),
            failed_count: 0,
            steps: vec![ToolStep {
                id: "tc_1".into(),
                name: "grep".into(),
                status: "completed".into(),
                detail: Some("timeline_projection".into()),
                full_input: None,
                full_output: None,
            }],
        };
        assert!(canonical_entry_matches(&work, "WORKED"));
        assert!(canonical_entry_matches(&work, "GREP"));
        assert!(canonical_entry_matches(&work, "TIMELINE_PROJECTION"));
        assert!(!canonical_entry_matches(&work, "nonexistent"));

        let reply = CanonicalTimelineEntry::AssistantReply {
            id: "a1".into(),
            text: "Updated the GPUI timeline view.".into(),
            footer: "Claude · 1.2s".into(),
        };
        assert!(canonical_entry_matches(&reply, "gpui"));
        assert!(canonical_entry_matches(&reply, "claude"));
        assert!(!canonical_entry_matches(&reply, "webpack"));

        let err = CanonicalTimelineEntry::Error {
            id: "e1".into(),
            text: "Provider gateway timeout".into(),
        };
        assert!(canonical_entry_matches(&err, "TIMEOUT"));
        assert!(!canonical_entry_matches(&err, "ok"));

        let retry = CanonicalTimelineEntry::Retry {
            id: "r1".into(),
            attempt: 2,
            message: "Rate limit exceeded".into(),
            next_ms: Some(10_000),
            action_title: Some("Quota notice".into()),
            action_label: Some("Manage billing".into()),
            action_link: Some("https://example.com/billing".into()),
        };
        assert!(canonical_entry_matches(&retry, "RATE LIMIT"));
        assert!(canonical_entry_matches(&retry, "billing"));
        assert!(!canonical_entry_matches(&retry, "disk full"));

        let compaction = CanonicalTimelineEntry::Compaction {
            id: "c1".into(),
            status: "completed".into(),
            reason: "auto".into(),
            summary: "Condensed 48 messages into memory".into(),
        };
        assert!(canonical_entry_matches(&compaction, "CONDENSED"));
        assert!(canonical_entry_matches(&compaction, "auto"));
        assert!(!canonical_entry_matches(&compaction, "failed"));

        let changes = CanonicalTimelineEntry::TurnChanges {
            id: "tc1".into(),
            files: vec![
                "apps/desktop-gpui/src/timeline_view.rs".into(),
                "apps/desktop-gpui/src/composer_media.rs".into(),
            ],
        };
        assert!(canonical_entry_matches(&changes, "COMPOSER_MEDIA"));
        assert!(!canonical_entry_matches(&changes, "cargo.toml"));
    }
}
