//! M5 — Full Human-in-the-Loop Docks (Decision Card with tradeoff/evidence/1..9/when,
//! Checkpoint, Plan Approval, MCP OAuth/Elicitation, Vault, WebSearch) & Subagent Timeline Cards.

use crate::app::RedcodeDesktop;
use crate::forms::{extract_checkpoint_details, field_is_visible, option_is_recommended};
use crate::icons::{RcIcon, icon_button};
use crate::state::{session_display_title, session_tree_ids, truncate_chars};
use redcode_client::{FormField, FormInfo, PermissionReply, PermissionRequest};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::{ApprovalPrompt, ListRow},
    base::{
        Alert, Badge, Button, ButtonVariant, Card, CardPadding, Eyebrow, Heading, StatusIndicator,
        Switch, Text, Tone,
    },
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

impl RedcodeDesktop {
    #[allow(clippy::too_many_arguments)]
    fn submit_inline_form_reply(
        &mut self,
        session_id: String,
        form_id: String,
        answers: BTreeMap<String, Value>,
        success_banner: Option<&'static str>,
        error_prefix: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.reply_form(&sid, &fid, &answers).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = success_banner.map(str::to_owned);
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("{error_prefix}: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("{error_prefix} (task error): {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel_inline_form(
        &mut self,
        session_id: String,
        form_id: String,
        error_prefix: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let generation = self.generation;
        let sid = session_id.clone();
        let fid = form_id.clone();
        let task = self
            .runtime
            .spawn(async move { client.cancel_form(&sid, &fid, None).await });

        cx.spawn_in(window, async move |owner, cx| {
            let result = task.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if app.generation != generation {
                    return;
                }
                match result {
                    Ok(Ok(())) => {
                        app.status_banner = None;
                        app.reload_active_session(session_id, window, cx);
                    }
                    Ok(Err(err)) => {
                        app.status_banner = Some(format!("{error_prefix}: {err}"));
                    }
                    Err(err) => {
                        app.status_banner = Some(format!("{error_prefix} (task error): {err}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Renders inline Subagent child-session cards directly in the timeline whenever
    /// the active session has delegated work to child sessions.
    pub fn render_subagent_timeline_strip(
        &self,
        a: &Appearance,
        desktop: &WeakEntity<Self>,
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

        let mut card = Card::new(a)
            .id("tl-subagents-card")
            .padding(CardPadding::Sm);

        for child in &children {
            let cid = child.id.clone();
            let cid_btn = cid.clone();
            let cid_row = cid.clone();
            let running = self.active_sessions.contains(&cid);
            card = card.child(
                ListRow::new(
                    a,
                    SharedString::from(format!("tl-sub-row-{cid}")),
                    truncate_chars(&session_display_title(child), 46),
                )
                .subtitle(
                    child
                        .agent
                        .clone()
                        .unwrap_or_else(|| "subagent".into()),
                )
                .leading(
                    StatusIndicator::new(a, if running { "Running" } else { "Done" }).tone(
                        if running {
                            Tone::Success
                        } else {
                            Tone::Neutral
                        },
                    ),
                )
                .trailing(icon_button(
                    a,
                    SharedString::from(format!("tl-open-sub-{cid}")),
                    RcIcon::ArrowRight,
                    "Open subagent tab",
                    false,
                    false,
                    {
                        let w = desktop.clone();
                        move |_, window, cx| {
                            cx.stop_propagation();
                            let _ = w.update(cx, |app, cx| {
                                app.select_session(cid_btn.clone(), window, cx);
                            });
                        }
                    },
                ))
                .on_click({
                    let w = desktop.clone();
                    move |_, window, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.select_session(cid_row.clone(), window, cx);
                        });
                    }
                }),
            );
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(Eyebrow::new(
                a,
                format!("Subagents ({})", children.len()),
            ))
            .child(card)
            .into_any_element()
    }

    /// Renders all 7 Human-in-the-Loop docks above the composer (including BFS bubbling from
    /// descendant subagents via `session_tree_ids`):
    /// 1. Permission (with protected bypass badge)  2. Question / Decision Card (minimize + progress + 1..9)
    /// 3. Plan Approval  4. Checkpoint  5. Vault Secret  6. WebSearch Consent  7. MCP Schema Elicitation.
    pub fn render_full_interaction_dock(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let mut stack = div().w_full().flex().flex_col().gap(s.gap_sm());

        // Collect BFS session tree (active session + child/grandchild subagents)
        let tree_ids: Vec<String> = self
            .selected_session_id
            .as_deref()
            .map(|id| session_tree_ids(&self.sessions, id))
            .unwrap_or_default();

        // Merge active session permissions + any descendant subagent permissions from global_permissions
        let mut perms: Vec<&PermissionRequest> = self.active_session.permissions.iter().collect();
        for gp in &self.global_permissions {
            if tree_ids.iter().any(|tid| tid == &gp.session_id)
                && !perms.iter().any(|existing| existing.id == gp.id)
            {
                perms.push(gp);
            }
        }

        for perm in perms {
            let sid = perm.session_id.clone();
            let rid_once = perm.id.clone();
            let rid_always = perm.id.clone();
            let rid_reject = perm.id.clone();
            let sid_always = sid.clone();
            let sid_reject = sid.clone();
            let from_subagent = self.selected_session_id.as_deref() != Some(sid.as_str());
            let is_protected = perm.metadata.contains_key("protected");

            let mut summary = perm
                .message
                .clone()
                .unwrap_or_else(|| format!("Allow tool `{}`?", perm.action));
            if !perm.resources.is_empty() {
                summary.push_str(&format!(" ({})", perm.resources.join(", ")));
            }
            if from_subagent {
                let sub_title = self
                    .sessions
                    .iter()
                    .find(|s| s.id == sid)
                    .map(session_display_title)
                    .unwrap_or_else(|| sid.clone());
                summary = format!("[Subagent: {sub_title}] {summary}");
            }

            let preview_lines =
                crate::engine::permission_preview_lines(&perm.action, &perm.metadata);
            if !preview_lines.is_empty() {
                let formatted: Vec<String> = preview_lines
                    .iter()
                    .take(6)
                    .map(|(label, value)| format!("{label}: {}", truncate_chars(value, 120)))
                    .collect();
                summary.push('\n');
                summary.push_str(&formatted.join("\n"));
                if preview_lines.len() > 6 {
                    summary.push_str(&format!("\n+{} more field(s)", preview_lines.len() - 6));
                }
            }

            let mut perm_group = div().w_full().flex().flex_col().gap(px(4.));
            if is_protected {
                perm_group = perm_group.child(
                    Alert::new(
                        a,
                        SharedString::from(format!("perm-prot-{}", perm.id)),
                        "Protected permission · manual approval required",
                    )
                    .tone(Tone::Danger),
                );
            }

            perm_group = perm_group.child(
                div()
                    .w_full()
                    .flex()
                    .items_end()
                    .gap(s.gap_sm())
                    .child(
                        div().flex_1().min_w_0().child(
                            ApprovalPrompt::new(
                                a,
                                SharedString::from(format!("perm-dock-{}", perm.id)),
                                format!("Permission · {}", perm.action),
                                summary,
                            )
                            .tone(if is_protected {
                                Tone::Danger
                            } else {
                                Tone::Warning
                            })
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
                        ),
                    )
                    .child(
                        div().flex_none().pb(px(2.)).child(
                            Button::new(
                                a,
                                SharedString::from(format!("perm-always-{}", perm.id)),
                                "Always allow",
                            )
                            .variant(ButtonVariant::Secondary)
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
                    ),
            );
            stack = stack.child(perm_group);
        }

        // Merge active session forms + bubbled descendant subagent forms
        let mut forms: Vec<&FormInfo> = self.active_session.forms.iter().collect();
        for gf in &self.global_forms {
            if tree_ids.iter().any(|tid| tid == &gf.session_id)
                && !forms.iter().any(|existing| existing.id == gf.id)
            {
                forms.push(gf);
            }
        }

        for form in forms {
            stack = stack.child(self.render_rich_form_card(a, form, cx));
        }

        stack.into_any_element()
    }

    pub(crate) fn render_rich_form_card(
        &self,
        a: &Appearance,
        form: &FormInfo,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let kind = form.kind().unwrap_or("form");
        let is_vault = kind.contains("vault");
        let is_websearch = kind == "websearch.provider";
        let is_plan = kind == "plan" || form.title.to_lowercase().contains("plan");
        let is_checkpoint = form.is_checkpoint();
        let is_mcp_oauth = kind.contains("oauth") || kind.contains("mcp");
        let minimized = self.minimized_forms.contains(&form.id);
        let fid_min = form.id.clone();

        // 5. SessionVaultDock — masked secret entry cleared immediately before RPC reply
        if is_vault {
            let fid_store = form.id.clone();
            let fid_decline = form.id.clone();
            let sid_store = form.session_id.clone();
            let sid_decline = form.session_id.clone();
            let secret_name = form
                .metadata
                .get("secret")
                .and_then(|s| s.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or(&form.title)
                .to_owned();
            let purpose = form
                .metadata
                .get("secret")
                .and_then(|s| s.get("purpose"))
                .and_then(|v| v.as_str())
                .unwrap_or("Secret is stored in the server vault and never echoed in transcripts or logs.")
                .to_owned();
            let field_key = form
                .fields
                .first()
                .and_then(|f| f.key().map(str::to_owned))
                .unwrap_or_else(|| "value".into());

            return Card::new(a)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .text_color(p.ink.gpui())
                                .child(RcIcon::Lock.render(px(14.)))
                                .child(Eyebrow::new(a, "VAULT SECRET REQUEST")),
                        )
                        .child(
                            Badge::new(a, SharedString::from(format!("vault-{}", form.id)), secret_name)
                                .tone(Tone::Warning),
                        ),
                )
                .child(Text::new(a, purpose).role(TextRole::Caption).muted(true))
                .child(a.field("vault-secret-field", &self.vault_secret_input, "Secret value"))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(s.gap_sm())
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("vault-decline-{}", form.id)),
                                "Decline",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.vault_secret_input
                                    .update(cx, |f, cx| f.set_value("", window, cx));
                                app.cancel_inline_form(
                                    sid_decline.clone(),
                                    fid_decline.clone(),
                                    "Failed to decline vault request",
                                    window,
                                    cx,
                                );
                            })),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("vault-store-{}", form.id)),
                                "Store securely",
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                let value = app.vault_secret_input.read(cx).value().to_string();
                                // Clear immediately before RPC so secret never lingers in UI state
                                app.vault_secret_input
                                    .update(cx, |f, cx| f.set_value("", window, cx));
                                if value.trim().is_empty() {
                                    app.status_banner =
                                        Some("Enter a secret value before storing.".into());
                                    cx.notify();
                                    return;
                                }
                                let mut ans = BTreeMap::new();
                                ans.insert(field_key.clone(), json!(value));
                                app.submit_inline_form_reply(
                                    sid_store.clone(),
                                    fid_store.clone(),
                                    ans,
                                    Some("Secret delivered to vault."),
                                    "Failed to store vault secret",
                                    window,
                                    cx,
                                );
                            })),
                        ),
                )
                .into_any_element();
        }

        // 6. SessionWebSearchDock — consent & provider selection (`websearch.provider`)
        if is_websearch {
            let fid_allow = form.id.clone();
            let fid_disable = form.id.clone();
            let sid_allow = form.session_id.clone();
            let sid_disable = form.session_id.clone();
            let mut provider_row = div().flex().flex_wrap().gap(px(4.));
            for (idx, prov) in self.websearch_providers.iter().enumerate() {
                let pid = prov.id.clone();
                let fid_p = form.id.clone();
                let sid_p = form.session_id.clone();
                provider_row = provider_row.child(
                    Button::new(
                        a,
                        SharedString::from(format!("ws-prov-{idx}")),
                        prov.name.clone().unwrap_or_else(|| prov.id.clone()),
                    )
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        let mut ans = BTreeMap::new();
                        ans.insert("provider".into(), json!(pid.clone()));
                        app.submit_inline_form_reply(
                            sid_p.clone(),
                            fid_p.clone(),
                            ans,
                            None,
                            "Failed to select web search provider",
                            window,
                            cx,
                        );
                    })),
                );
            }

            return Card::new(a)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_color(p.ink.gpui())
                        .child(RcIcon::Globe.render(px(14.)))
                        .child(Eyebrow::new(a, "WEB SEARCH CONSENT")),
                )
                .child(Heading::new(a, form.title.clone()).level(4))
                .when(!self.websearch_providers.is_empty(), |c| c.child(provider_row))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(s.gap_sm())
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("ws-disable-{}", form.id)),
                                "Disable",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                let mut ans = BTreeMap::new();
                                ans.insert("choice".into(), json!("disable"));
                                app.submit_inline_form_reply(
                                    sid_disable.clone(),
                                    fid_disable.clone(),
                                    ans,
                                    None,
                                    "Failed to update web search consent",
                                    window,
                                    cx,
                                );
                            })),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("ws-allow-{}", form.id)),
                                "Allow (Any provider)",
                            )
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                let mut ans = BTreeMap::new();
                                ans.insert("choice".into(), json!("allow"));
                                app.submit_inline_form_reply(
                                    sid_allow.clone(),
                                    fid_allow.clone(),
                                    ans,
                                    None,
                                    "Failed to update web search consent",
                                    window,
                                    cx,
                                );
                            })),
                        ),
                )
                .into_any_element();
        }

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
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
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
                            )
                            .child(icon_button(
                                a,
                                SharedString::from(format!("form-min-{}", form.id)),
                                if minimized {
                                    RcIcon::ChevronRight
                                } else {
                                    RcIcon::ChevronDown
                                },
                                if minimized {
                                    "Expand card"
                                } else {
                                    "Collapse card"
                                },
                                false,
                                false,
                                cx.listener(move |app, _, _, cx| {
                                    if !app.minimized_forms.remove(&fid_min) {
                                        app.minimized_forms.insert(fid_min.clone());
                                    }
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(Heading::new(a, form.title.clone()).level(4));

        if minimized {
            return card.into_any_element();
        }

        if is_plan
            && let Some(plan_md) = form
                .metadata
                .get("plan")
                .or_else(|| form.metadata.get("markdown"))
                .or_else(|| form.metadata.get("body"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
        {
            card = card.child(
                div()
                    .id(SharedString::from(format!("plan-md-preview-{}", form.id)))
                    .w_full()
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .rounded(a.panel_radius())
                    .border_1()
                    .border_color(p.border.gpui())
                    .bg(p.sunken.gpui())
                    .p(s.inset_sm())
                    .child(crate::markdown::render_markdown_body_streaming(
                        a,
                        &format!("plan-{}", form.id),
                        plan_md,
                        false,
                    )),
            );
        }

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
        let empty_values = crate::forms::FormDraftValues::default();
        let draft_vals = draft.map(|d| &d.values).unwrap_or(&empty_values);
        let empty_overrides = BTreeMap::new();
        let visible_fields: Vec<&FormField> = form
            .fields
            .iter()
            .filter(|f| field_is_visible(f, draft_vals, &empty_overrides))
            .collect();
        if visible_fields.len() > 1 {
            let answered = visible_fields
                .iter()
                .filter(|f| match f {
                    FormField::String { key, .. } => draft_vals
                        .strings
                        .get(key)
                        .is_some_and(|v| !v.trim().is_empty()),
                    FormField::Boolean { key, .. } => draft_vals.bools.contains_key(key),
                    FormField::Number { key, .. } | FormField::Integer { key, .. } => draft_vals
                        .strings
                        .get(key)
                        .is_some_and(|v| !v.trim().is_empty()),
                    FormField::Multiselect { key, .. } => draft_vals
                        .multiselects
                        .get(key)
                        .is_some_and(|s| !s.is_empty()),
                    _ => true,
                })
                .count();
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        Text::new(
                            a,
                            format!(
                                "Progress: {answered} of {} questions ready",
                                visible_fields.len()
                            ),
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    )
                    .child(
                        Text::new(a, "Keys 1–9 pick options")
                            .role(TextRole::Caption)
                            .muted(true),
                    ),
            );
        }

        for field in visible_fields {
            match field {
                FormField::String {
                    key,
                    title,
                    description,
                    options,
                    custom,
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
                            let mut opt_card = Card::new(a)
                                .padding(CardPadding::Sm)
                                .tone(if selected {
                                    Tone::Info
                                } else {
                                    Tone::Neutral
                                })
                                .child(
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
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(6.))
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
                                        )
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!(
                                                    "fopt-{}-{}-{}",
                                                    form.id, key, opt_idx
                                                )),
                                                if selected { "Selected" } else { "Select" },
                                            )
                                            .variant(if selected {
                                                ButtonVariant::Primary
                                            } else {
                                                ButtonVariant::Secondary
                                            })
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, _, cx| {
                                                app.set_form_string(
                                                    &fid,
                                                    fkey.clone(),
                                                    oval.clone(),
                                                    cx,
                                                );
                                            })),
                                        ),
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
                        if custom.unwrap_or(false)
                            && let Some(input_state) = draft.and_then(|d| d.inputs.get(key))
                        {
                            fcol = fcol.child(a.field(
                                SharedString::from(format!("fstr-custom-{}-{}", form.id, key)),
                                input_state,
                                "Other (custom answer)",
                            ));
                        }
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
                                Switch::new(
                                    a,
                                    SharedString::from(format!("fbool-{}-{}", form.id, key)),
                                    if current { "Yes" } else { "No" },
                                    current,
                                )
                                .on_change(cx.listener(move |app, checked: &bool, _, cx| {
                                    let cur = app
                                        .form_drafts
                                        .get(&fid)
                                        .and_then(|d| d.values.bools.get(&fkey))
                                        .copied()
                                        .unwrap_or(false);
                                    if cur != *checked {
                                        app.toggle_form_bool(&fid, fkey.clone(), cx);
                                    }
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
                    custom,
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
                            Button::new(
                                a,
                                SharedString::from(format!("fms-{}-{}-{}", form.id, key, idx)),
                                opt.label.clone(),
                            )
                            .variant(if sel {
                                ButtonVariant::Primary
                            } else {
                                ButtonVariant::Secondary
                            })
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                app.toggle_form_multiselect(&fid, fkey.clone(), oval.clone(), cx);
                            })),
                        );
                    }
                    let mut ms_col = div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            Text::new(a, title.clone().unwrap_or_else(|| key.clone()))
                                .role(TextRole::Caption)
                                .medium(true),
                        )
                        .child(chips);
                    if custom.unwrap_or(false)
                        && let Some(input_state) = draft.and_then(|d| d.inputs.get(key))
                    {
                        ms_col = ms_col.child(a.field(
                            SharedString::from(format!("fms-custom-{}-{}", form.id, key)),
                            input_state,
                            "Add custom option",
                        ));
                    }
                    card = card.child(ms_col);
                }
                FormField::External {
                    key,
                    url,
                    title,
                    description,
                    ..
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
