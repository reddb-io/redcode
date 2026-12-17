//! Wave 1 — System 1 / System 2 Dual-Reasoning control (`packages/app/src/composer/reasoning/`)
//! and `DialogIntelligence` modal inspecting Principal, Fast, Evaluator roles and recent S1 evaluations.

use crate::app::RedcodeDesktop;
use crate::composer::ReasoningMode;
use crate::icons::{
    GhostMenuItem, RcIcon, ghost_chip_dropdown, ghost_icon_dropdown, icon_button,
};
use crate::state::{Page, SettingsSection, truncate_chars};
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::PropertyPanel,
    base::{
        Badge, Button, ButtonVariant, Card, Eyebrow, Heading, Text, ToggleGroup, ToggleOption, Tone,
    },
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::Value;

impl RedcodeDesktop {
    /// Derives a concise live label for the S1/S2 reasoning control in the composer footer.
    pub fn reasoning_footer_label(&self) -> String {
        if let Some(status) = self.intelligence_status.as_ref() {
            let eff = status
                .pointer("/effective/reasoning")
                .or_else(|| status.get("effectiveMode"))
                .or_else(|| status.get("mode"))
                .and_then(Value::as_str)
                .unwrap_or("single");
            if let Some(eval) = status.get("latestEvaluation").and_then(Value::as_object) {
                if eval.get("flagged").and_then(Value::as_bool) == Some(true) {
                    return "S1 flagged".into();
                }
                if let Some(conf) = eval.get("confidence").and_then(Value::as_f64) {
                    let pct = if conf <= 1.0 {
                        (conf * 100.0).round() as i64
                    } else {
                        conf.round() as i64
                    };
                    return format!("S1 {pct}% sure");
                }
            }
            if eff == "observe" {
                return "S1 observing".into();
            }
            if eff == "dual" {
                let eval_model = status
                    .get("evaluator")
                    .and_then(|e| e.get("modelID").or_else(|| e.get("model")))
                    .and_then(Value::as_str)
                    .map(|m| truncate_chars(m, 14));
                return match eval_model {
                    Some(m) => format!("Dual · {m}"),
                    None => "Dual · S1".into(),
                };
            }
        }
        match self.reasoning_mode {
            ReasoningMode::Default => "Single".into(),
            other => other.short_label().to_owned(),
        }
    }

    /// Renders the S1/S2 dual-reasoning selector in the composer footer (`brain` icon + mode menu).
    pub fn render_reasoning_footer_control(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.entity().downgrade();
        let mut actions: Vec<GhostMenuItem> = ReasoningMode::ALL
            .iter()
            .map(|&mode| {
                let w = weak.clone();
                let prefix = if self.reasoning_mode == mode { "✓ " } else { "" };
                GhostMenuItem::new(format!("{prefix}{}", mode.menu_label()), move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.set_reasoning_mode(mode, window, cx);
                    });
                })
            })
            .collect();

        actions.push(GhostMenuItem::new(
            "S1 / S2 · Models & evaluations…",
            {
                let w = weak.clone();
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.open_intelligence_dialog(window, cx);
                    });
                }
            },
        ));

        let label = self.reasoning_footer_label();
        let active = self.reasoning_mode == ReasoningMode::Dual
            || self.reasoning_mode == ReasoningMode::Observe;
        if !active {
            return ghost_icon_dropdown(
                a,
                "composer-reasoning-s1s2",
                RcIcon::Brain,
                format!("Reasoning: {label} (S1/S2 dual-reasoning)"),
                Anchor::BottomLeft,
                actions,
            );
        }
        ghost_chip_dropdown(
            a,
            "composer-reasoning-s1s2",
            None,
            Some(RcIcon::Brain),
            label,
            true,
            true,
            "System 1 / System 2 dual-reasoning mode",
            Anchor::BottomLeft,
            actions,
        )
    }

    /// Renders `DialogIntelligence` modal inspecting S1/S2 dual-reasoning configuration & evaluations.
    pub fn render_intelligence_dialog(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let status = self.intelligence_status.as_ref();
        let effective_mode = status
            .and_then(|v| {
                v.pointer("/effective/reasoning").or_else(|| v.get("effectiveMode"))
                    .or_else(|| v.get("mode"))
                    .and_then(Value::as_str)
            })
            .unwrap_or(self.reasoning_mode.api_value())
            .to_owned();
        let source = status
            .and_then(|v| v.pointer("/effective/source").or_else(|| v.get("source")).and_then(Value::as_str))
            .unwrap_or("session")
            .to_owned();
        let principal = status
            .and_then(|v| v.get("principal"))
            .and_then(|m| {
                m.as_str()
                    .or_else(|| m.get("modelID").and_then(Value::as_str))
            })
            .unwrap_or("Active session model")
            .to_owned();
        let fast = status
            .and_then(|v| v.get("fast"))
            .and_then(|m| {
                m.as_str()
                    .or_else(|| m.get("modelID").and_then(Value::as_str))
            })
            .unwrap_or("Reuse principal")
            .to_owned();
        let evaluator = status
            .and_then(|v| v.pointer("/settings/evaluator").or_else(|| v.get("evaluator")))
            .and_then(|m| {
                m.as_str()
                    .or_else(|| m.get("modelID").and_then(Value::as_str))
                    .or_else(|| m.get("model").and_then(Value::as_str))
            })
            .unwrap_or("Not configured")
            .to_owned();

        let roles_panel = PropertyPanel::new(a)
            .title("System 1 / System 2 Roles")
            .property("Effective mode", format!("{effective_mode} ({source})"))
            .property("Principal (S2)", principal)
            .property("Fast model", fast)
            .property("Evaluator (S1)", evaluator);

        let eval_entries: Vec<&Value> = self
            .intelligence_history
            .as_ref()
            .and_then(|v| {
                v.get("data")
                    .or_else(|| v.get("evaluations"))
                    .or(Some(v))
                    .and_then(Value::as_array)
            })
            .map(|arr| arr.iter().take(30).collect())
            .unwrap_or_default();

        let mut history_col = div().flex().flex_col().gap(px(6.));
        if eval_entries.is_empty() {
            history_col = history_col.child(
                Text::new(
                    a,
                    "No System 1 evaluations recorded yet. Enable Observe or Dual mode to trace evaluations.",
                )
                .role(TextRole::Caption)
                .muted(true),
            );
        } else {
            for (idx, item) in eval_entries.iter().enumerate() {
                let verdict = item
                    .get("verdict")
                    .or_else(|| item.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or("ok")
                    .to_owned();
                let summary = item
                    .get("summary")
                    .or_else(|| item.get("reason"))
                    .and_then(Value::as_str)
                    .unwrap_or("Evaluation completed")
                    .to_owned();
                let dur = item
                    .get("durationMs")
                    .and_then(Value::as_u64)
                    .map(|ms| format!("{ms}ms"))
                    .unwrap_or_default();
                let tone = if verdict.contains("flag") || verdict.contains("issue") {
                    Tone::Warning
                } else {
                    Tone::Success
                };
                history_col = history_col.child(
                    Card::new(a)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("s1-eval-{idx}")),
                                        verdict,
                                    )
                                    .tone(tone),
                                )
                                .when(!dur.is_empty(), |r| {
                                    r.child(Text::new(a, dur).role(TextRole::Caption).muted(true))
                                }),
                        )
                        .child(Text::new(a, summary).role(TextRole::Caption).muted(true)),
                );
            }
        }

        div()
            .id("dialog-intelligence-card")
            .w_full()
            .rounded(a.panel_radius())
            .bg(p.raised.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_sm())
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
                            .child(RcIcon::Brain.render(px(16.)))
                            .child(Heading::new(a, "S1 / S2 Dual-Reasoning Intelligence").level(3)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Button::new(a, "btn-s1s2-configure", "Configure in Settings")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.intelligence_dialog_open = false;
                                        app.page = Page::Connection;
                                        app.select_settings_section(
                                            SettingsSection::Models,
                                            window,
                                            cx,
                                        );
                                        cx.notify();
                                    })),
                            )
                            .child(icon_button(
                                a,
                                "btn-s1s2-close",
                                RcIcon::Close,
                                "Close",
                                false,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.intelligence_dialog_open = false;
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(roles_panel)
            .child(
                ToggleGroup::new(
                    a,
                    "s1s2-mode-group",
                    "Reasoning mode",
                    [
                        ToggleOption::new(ReasoningMode::Default.api_value(), "Default"),
                        ToggleOption::new(ReasoningMode::Single.api_value(), "Single"),
                        ToggleOption::new(ReasoningMode::Observe.api_value(), "Observe"),
                        ToggleOption::new(ReasoningMode::Dual.api_value(), "Dual"),
                    ],
                )
                .value(self.reasoning_mode.api_value())
                .on_change(cx.listener(|app, val: &SharedString, window, cx| {
                    let mode = match val.as_ref() {
                        "single" => ReasoningMode::Single,
                        "observe" => ReasoningMode::Observe,
                        "dual" => ReasoningMode::Dual,
                        _ => ReasoningMode::Default,
                    };
                    app.set_reasoning_mode(mode, window, cx);
                })),
            )
            .child(Eyebrow::new(a, "Recent System 1 Evaluations"))
            .child(
                div()
                    .id("s1s2-history-scroll")
                    .max_h(px(180.))
                    .overflow_y_scroll()
                    .child(history_col),
            )
            .into_any_element()
    }
}
