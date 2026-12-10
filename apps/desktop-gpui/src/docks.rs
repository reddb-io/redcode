//! M5 — Full Human-in-the-Loop Docks (Decision Card with tradeoff/evidence/1..9/when,
//! Checkpoint, Plan Approval, MCP OAuth/Elicitation, Vault, WebSearch) & Subagent Timeline Cards.

use crate::app::RedcodeDesktop;
use crate::forms::{extract_checkpoint_details, option_is_recommended};
use crate::state::{session_display_title, truncate_chars};
use redcode_client::{FormField, FormInfo, PermissionReply};
use reddb_design_system_gpui::{
    Appearance, ButtonStyle, ControlSize, TextRole,
    app::ApprovalPrompt,
    base::{Badge, Button, ButtonVariant, Card, Eyebrow, Heading, StatusIndicator, Text, Tone},
    gpui::{prelude::FluentBuilder as _, *},
};

impl RedcodeDesktop {
    /// Renders inline Subagent child-session cards directly in the timeline whenever
    /// the active session has delegated work to child sessions.
    pub fn render_subagent_timeline_strip(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(active_id) = self.selected_session_id.as_deref() else {
            return div().into_any_element();
        };
        let children: Vec<_> = self
            .sessions
            .iter()
            .filter(|s| s.parent_id.as_deref() == Some(active_id))
            .collect();
        if children.is_empty() {
            return div().into_any_element();
        }
        let s = a.spatial();
        let mut strip = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(Eyebrow::new(
                a,
                format!("Subagents ({})", children.len()),
            ));

        for child in children {
            let cid = child.id.clone();
            let running = self.active_sessions.contains(&cid);
            strip = strip.child(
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
                                .items_center()
                                .gap(s.gap_sm())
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
                                )
                                .child(
                                    Text::new(
                                        a,
                                        truncate_chars(&session_display_title(child), 46),
                                    )
                                    .role(TextRole::Caption)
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
                            Button::new(
                                a,
                                SharedString::from(format!("tl-open-sub-{cid}")),
                                "Open Tab →",
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.select_session(cid.clone(), window, cx);
                            })),
                        ),
                ),
            );
        }
        strip.into_any_element()
    }

    /// Renders all pending Human-in-the-Loop docks above the composer:
    /// Permission prompts, Checkpoints, Plan Approvals, Decision Cards (`tradeoff`, `evidence`, `1..9`),
    /// MCP Elicitation/OAuth external links, and Vault/WebSearch quick triggers.
    pub fn render_full_interaction_dock(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut stack = div().w_full().flex().flex_col().gap(s.gap_sm());

        for perm in &self.active_session.permissions {
            let sid = perm.session_id.clone();
            let rid_once = perm.id.clone();
            let rid_always = perm.id.clone();
            let rid_reject = perm.id.clone();
            let sid_always = sid.clone();
            let sid_reject = sid.clone();

            let mut summary = perm
                .message
                .clone()
                .unwrap_or_else(|| format!("Allow tool `{}`?", perm.action));
            if !perm.resources.is_empty() {
                summary.push_str(&format!(" ({})", perm.resources.join(", ")));
            }

            stack = stack.child(
                ApprovalPrompt::new(
                    a,
                    SharedString::from(format!("perm-dock-{}", perm.id)),
                    format!("Permission · {}", perm.action),
                    summary,
                )
                .on_approve(cx.listener(move |app, _, window, cx| {
                    app.reply_permission_for_session(
                        sid.clone(),
                        rid_once.clone(),
                        PermissionReply::Once,
                        window,
                        cx,
                    );
                }))
                .on_deny(cx.listener(move |app, _, window, cx| {
                    app.reply_permission_for_session(
                        sid_reject.clone(),
                        rid_reject.clone(),
                        PermissionReply::Reject,
                        window,
                        cx,
                    );
                })),
            );
            stack = stack.child(
                div().flex().justify_end().child(
                    Button::new(
                        a,
                        SharedString::from(format!("perm-always-{}", perm.id)),
                        "Always allow for this rule",
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.reply_permission_for_session(
                            sid_always.clone(),
                            rid_always.clone(),
                            PermissionReply::Always,
                            window,
                            cx,
                        );
                    })),
                ),
            );
        }

        for form in &self.active_session.forms {
            stack = stack.child(self.render_rich_form_card(a, form, cx));
        }

        stack.into_any_element()
    }

    fn render_rich_form_card(
        &self,
        a: &Appearance,
        form: &FormInfo,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let kind = form.kind().unwrap_or("form");
        let is_plan = kind == "plan" || form.title.to_lowercase().contains("plan");
        let is_checkpoint = form.is_checkpoint();
        let is_mcp_oauth = kind.contains("oauth") || kind.contains("mcp");

        let eyebrow_label = if is_checkpoint {
            "CHECKPOINT GATE"
        } else if is_plan {
            "PLAN APPROVAL"
        } else if is_mcp_oauth {
            "MCP AUTH / ELICITATION"
        } else {
            "DECISION / INPUT REQUEST"
        };

        let mut card = Card::new(a)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(Eyebrow::new(a, eyebrow_label))
                    .child(
                        Badge::new(
                            a,
                            SharedString::from(format!("form-kind-{}", form.id)),
                            kind.to_owned(),
                        )
                        .tone(if is_checkpoint || is_plan {
                            Tone::Warning
                        } else {
                            Tone::Info
                        }),
                    ),
            )
            .child(Heading::new(a, form.title.clone()).level(4));

        if is_checkpoint {
            let cp = extract_checkpoint_details(form);
            if !cp.summary.trim().is_empty() {
                card = card.child(Text::new(a, cp.summary).role(TextRole::Body));
            }
            if !cp.checklist.is_empty() {
                let mut cl = div().flex().flex_col().gap(px(2.));
                for item in cp.checklist {
                    cl = cl.child(
                        Text::new(a, format!("☐ {item}"))
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                }
                card = card.child(cl);
            }
            if !cp.files.is_empty() {
                card = card.child(
                    Text::new(a, format!("Files: {}", cp.files.join(", ")))
                        .role(TextRole::Code)
                        .muted(true),
                );
            }
        }

        let draft = self.form_drafts.get(&form.id);

        for field in &form.fields {
            match field {
                FormField::String {
                    key,
                    title,
                    description,
                    options,
                    ..
                } => {
                    let label = title.clone().unwrap_or_else(|| key.clone());
                    let mut fcol = div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(Text::new(a, label).role(TextRole::Caption).medium(true))
                        .when_some(description.clone(), |c, d| {
                            c.child(Text::new(a, d).role(TextRole::Caption).muted(true))
                        });

                    if let Some(opts) = options {
                        let current_val = draft
                            .and_then(|d| d.values.strings.get(key))
                            .map(String::as_str);
                        let mut opts_col = div().flex().flex_col().gap(px(4.));
                        for (opt_idx, opt) in opts.iter().enumerate() {
                            let selected = current_val == Some(opt.value.as_str());
                            let rec = option_is_recommended(form, key, &opt.value);
                            let fid = form.id.clone();
                            let fkey = key.clone();
                            let oval = opt.value.clone();
                            let shortcut = if opt_idx < 9 {
                                format!("[{}] ", opt_idx + 1)
                            } else {
                                String::new()
                            };
                            let mut opt_card = div()
                                .id(SharedString::from(format!(
                                    "fopt-{}-{}-{}",
                                    form.id, key, opt_idx
                                )))
                                .p(s.inset_sm())
                                .rounded(a.radius())
                                .border_1()
                                .border_color(if selected {
                                    p.primary.gpui()
                                } else {
                                    p.border.gpui()
                                })
                                .bg(if selected {
                                    p.selected.gpui()
                                } else {
                                    p.canvas.gpui()
                                })
                                .hover(|st| st.bg(p.hover.gpui()))
                                .cursor_pointer()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.set_form_string(&fid, fkey.clone(), oval.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            Text::new(a, format!("{shortcut}{}", opt.label))
                                                .role(TextRole::Caption)
                                                .medium(true),
                                        )
                                        .when(rec, |r| {
                                            r.child(
                                                Badge::new(
                                                    a,
                                                    SharedString::from(format!(
                                                        "rec-{}-{}",
                                                        form.id, opt_idx
                                                    )),
                                                    "Recommended",
                                                )
                                                .tone(Tone::Success),
                                            )
                                        }),
                                );
                            if let Some(ref desc) = opt.description {
                                opt_card = opt_card.child(
                                    Text::new(a, desc.clone())
                                        .role(TextRole::Caption)
                                        .muted(true),
                                );
                            }
                            if let Some(ref tradeoff) = opt.tradeoff {
                                opt_card = opt_card.child(
                                    Text::new(a, format!("Tradeoff: {tradeoff}"))
                                        .role(TextRole::Caption)
                                        .muted(true),
                                );
                            }
                            if let Some(ref evidence) = opt.evidence {
                                opt_card = opt_card.child(
                                    Text::new(a, format!("Evidence: {evidence}"))
                                        .role(TextRole::Code)
                                        .muted(true),
                                );
                            }
                            opts_col = opts_col.child(opt_card);
                        }
                        fcol = fcol.child(opts_col);
                    } else if let Some(input_state) = draft.and_then(|d| d.inputs.get(key)) {
                        fcol = fcol.child(a.field(
                            SharedString::from(format!("fstr-{}-{}", form.id, key)),
                            input_state,
                            field.label().to_owned(),
                        ));
                    }
                    card = card.child(fcol);
                }
                FormField::Boolean {
                    key,
                    title,
                    description,
                    ..
                } => {
                    let current = draft
                        .and_then(|d| d.values.bools.get(key))
                        .copied()
                        .unwrap_or(false);
                    let fid = form.id.clone();
                    let fkey = key.clone();
                    card = card.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(a, title.clone().unwrap_or_else(|| key.clone()))
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .when_some(description.clone(), |c, d| {
                                        c.child(
                                            Text::new(a, d).role(TextRole::Caption).muted(true),
                                        )
                                    }),
                            )
                            .child(
                                a.button(
                                    SharedString::from(format!("fbool-{}-{}", form.id, key)),
                                    if current { "Yes" } else { "No" },
                                    ButtonStyle::Segment { selected: current },
                                    None,
                                )
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    app.toggle_form_bool(&fid, fkey.clone(), cx);
                                })),
                            ),
                    );
                }
                FormField::Number { key, title, .. } | FormField::Integer { key, title, .. } => {
                    if let Some(input_state) = draft.and_then(|d| d.inputs.get(key)) {
                        card = card.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(
                                    Text::new(a, title.clone().unwrap_or_else(|| key.clone()))
                                        .role(TextRole::Caption)
                                        .medium(true),
                                )
                                .child(a.field(
                                    SharedString::from(format!("fnum-{}-{}", form.id, key)),
                                    input_state,
                                    field.label().to_owned(),
                                )),
                        );
                    }
                }
                FormField::Multiselect {
                    key,
                    title,
                    options,
                    ..
                } => {
                    let chosen = draft.and_then(|d| d.values.multiselects.get(key));
                    let mut chips = div().flex().flex_wrap().gap(px(4.));
                    for (idx, opt) in options.iter().enumerate() {
                        let sel = chosen.is_some_and(|set| set.contains(&opt.value));
                        let fid = form.id.clone();
                        let fkey = key.clone();
                        let oval = opt.value.clone();
                        chips = chips.child(
                            a.button(
                                SharedString::from(format!("fms-{}-{}-{}", form.id, key, idx)),
                                opt.label.clone(),
                                ButtonStyle::Segment { selected: sel },
                                None,
                            )
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.toggle_form_multiselect(&fid, fkey.clone(), oval.clone(), cx);
                            })),
                        );
                    }
                    card = card.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                Text::new(a, title.clone().unwrap_or_else(|| key.clone()))
                                    .role(TextRole::Caption)
                                    .medium(true),
                            )
                            .child(chips),
                    );
                }
                FormField::External {
                    key,
                    url,
                    title,
                    description,
                } => {
                    let open_url = url.clone();
                    card = card.child(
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
                                        Text::new(a, title.clone().unwrap_or_else(|| key.clone()))
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .when_some(description.clone(), |c, d| {
                                        c.child(
                                            Text::new(a, d).role(TextRole::Caption).muted(true),
                                        )
                                    }),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("fext-{}-{}", form.id, key)),
                                    "Open External Link ↗",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(move |_, _, cx| {
                                    cx.open_url(&open_url);
                                }),
                            ),
                    );
                }
                FormField::Other => {}
            }
        }

        if is_checkpoint
            && let Some(note_input) = draft.and_then(|d| d.checkpoint_note.as_ref())
        {
            let fid_ok = form.id.clone();
            let fid_rev = form.id.clone();
            let fid_rej = form.id.clone();
            card = card
                .child(a.field(
                    SharedString::from(format!("cp-note-{}", form.id)),
                    note_input,
                    "Optional checkpoint note",
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_end()
                        .gap(s.gap_sm())
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("cp-rej-{}", form.id)),
                                "Reject",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.reply_checkpoint(fid_rej.clone(), "reject", window, cx);
                            })),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("cp-rev-{}", form.id)),
                                "Request Changes",
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.reply_checkpoint(
                                    fid_rev.clone(),
                                    "request_changes",
                                    window,
                                    cx,
                                );
                            })),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("cp-ok-{}", form.id)),
                                "Approve Checkpoint",
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.reply_checkpoint(fid_ok.clone(), "approve", window, cx);
                            })),
                        ),
                );
            return card.into_any_element();
        }

        let form_id_submit = form.id.clone();
        let form_id_cancel = form.id.clone();
        card = card.child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(s.gap_sm())
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("fcancel-{}", form.id)),
                        "Cancel",
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.cancel_form(form_id_cancel.clone(), window, cx);
                    })),
                )
                .child(
                    Button::new(
                        a,
                        SharedString::from(format!("fsubmit-{}", form.id)),
                        if is_checkpoint {
                            "Submit Checkpoint"
                        } else if is_plan {
                            "Approve Plan"
                        } else {
                            "Submit Answer"
                        },
                    )
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.submit_form(form_id_submit.clone(), window, cx);
                    })),
                ),
        );

        card.into_any_element()
    }
}
