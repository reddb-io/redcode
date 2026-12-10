//! Wave 3 — Deep Real Workbench Extensions matching `packages/gui-extensions/src/`:
//! - `delivery`: 7 sub-tabs (`overview`, `artifacts`, `resources`, `skills`, `monitors`, `hooks`, `automations`)
//! - `review`: 3 modes (`lastTurn`, `git`, `branch`), Unified/Split side-by-side diff, Init Git, inline comments
//! - `file`: Dual-tab (`All` | `Changes`), Open-in-App (`Explorer`/`VS Code`/`Cursor`/`Zed`/`PowerShell`), Rich Artifact Preview
//! - `terminal`: Real VT100/ANSI SGR-colored screen renderer (`vt100.rs`) + `Ctrl+C`/`Ctrl+D` + multi-tab PTY
//! - `details`: Move session to worktree + MCP/Plugins/Skills/LSP service panel
//! - `debug`: `window.bottom` live performance & SSE metrics strip.

use crate::app::RedcodeDesktop;
use crate::diff::parse_unified_patch;
use crate::icons::{
    GhostMenuItem, RcIcon, ghost_chip_dropdown, ghost_icon_dropdown, icon_button,
};
use crate::markdown::render_markdown_body;
use crate::state::{InspectorTab, directory_basename, session_display_title, truncate_chars};
use crate::vt100::{AnsiTone, parse_vt100_lines};
use reddb_design_system_gpui::{
    Appearance, ControlSize, SeriesRole, TextRole,
    app::{Diff, DiffLine, PropertyPanel},
    base::{
        Button, ButtonVariant, Card, CodeBlock, EmptyState, Eyebrow, StatusIndicator, Text, Tone,
    },
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeliverySubtab {
    #[default]
    Overview,
    Artifacts,
    Resources,
    Skills,
    Monitors,
    Hooks,
    Automations,
}

impl DeliverySubtab {
    pub const ALL: [Self; 7] = [
        Self::Overview,
        Self::Artifacts,
        Self::Resources,
        Self::Skills,
        Self::Monitors,
        Self::Hooks,
        Self::Automations,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Artifacts => "Artifacts",
            Self::Resources => "Resources",
            Self::Skills => "Skills",
            Self::Monitors => "Monitors",
            Self::Hooks => "Hooks",
            Self::Automations => "Automations",
        }
    }

    pub fn icon(self) -> RcIcon {
        match self {
            Self::Overview => RcIcon::Activity,
            Self::Artifacts => RcIcon::Layers,
            Self::Resources => RcIcon::Folder,
            Self::Skills => RcIcon::Sparkles,
            Self::Monitors => RcIcon::Cpu,
            Self::Hooks => RcIcon::Wrench,
            Self::Automations => RcIcon::Clock,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReviewDiffMode {
    #[default]
    LastTurn,
    Git,
    Branch,
}

impl ReviewDiffMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::LastTurn => "Last turn",
            Self::Git => "Git uncommitted",
            Self::Branch => "Branch diff",
        }
    }

    pub fn api_mode(self) -> &'static str {
        match self {
            Self::LastTurn => "turn",
            Self::Git => "git",
            Self::Branch => "branch",
        }
    }
}

impl RedcodeDesktop {
    /// Launches an external OS app for a path (`Explorer`, `VS Code`, `Cursor`, `Zed`, `PowerShell`).
    pub fn open_path_in_app(&mut self, app_id: &str, path: &str, cx: &mut Context<Self>) {
        let res = match app_id {
            "explorer" => {
                #[cfg(target_os = "windows")]
                {
                    std::process::Command::new("explorer").arg(path).spawn()
                }
                #[cfg(target_os = "macos")]
                {
                    std::process::Command::new("open").arg(path).spawn()
                }
                #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
                {
                    std::process::Command::new("xdg-open").arg(path).spawn()
                }
            }
            "vscode" => std::process::Command::new("code").arg(path).spawn(),
            "cursor" => std::process::Command::new("cursor").arg(path).spawn(),
            "zed" => std::process::Command::new("zed").arg(path).spawn(),
            "powershell" => std::process::Command::new("powershell")
                .args(["-NoExit", "-Command", &format!("Set-Location '{path}'")])
                .spawn(),
            _ => return,
        };
        match res {
            Ok(_) => self.status_banner = Some(format!("Opened {path} in {app_id}.")),
            Err(err) => {
                self.status_banner = Some(format!("Could not launch {app_id}: {err}"));
            }
        }
        cx.notify();
    }

    pub fn switch_review_mode(
        &mut self,
        mode: ReviewDiffMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.review_diff_mode = mode;
        let dir = self.active_directory(cx);
        let sid = self.selected_session_id.clone();
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            match mode {
                ReviewDiffMode::LastTurn => {
                    if let Some(s) = sid {
                        client.list_session_diffs(&s).await
                    } else {
                        Ok(Vec::new())
                    }
                }
                ReviewDiffMode::Git | ReviewDiffMode::Branch => {
                    client.vcs_diff(&dir, mode.api_mode()).await
                }
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok(Ok(diffs)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        app.active_session.diffs = diffs;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub fn load_delivery_deep_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dir = self.active_directory(cx);
        let sid = self.selected_session_id.clone();
        let client = self.client.clone();
        let generation = self.generation;
        let task = self.runtime.spawn(async move {
            let hooks = client.list_hooks(&dir).await.ok();
            let session_autos = if let Some(ref s) = sid {
                client.list_session_automations(s).await.ok()
            } else {
                None
            };
            let plugins = client.list_plugins(&dir).await.ok();
            (hooks, session_autos, plugins)
        });
        cx.spawn_in(window, async move |owner, cx| {
            if let Ok((hooks, autos, plugins)) = task.await {
                let _ = owner.update_in(cx, |app, _, cx| {
                    if app.generation == generation {
                        if let Some(h) = hooks {
                            app.workspace_hooks = Some(h);
                        }
                        if let Some(a) = autos {
                            app.session_automations = a;
                        }
                        if let Some(pl) = plugins {
                            app.server_plugins = pl;
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// 7-Subtab Delivery Mission Control (`overview`, `artifacts`, `resources`, `skills`, `monitors`, `hooks`, `automations`).
    pub fn render_delivery_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let mut icon_strip = div().flex().items_center().gap(px(2.));
        for sub in DeliverySubtab::ALL {
            let active = self.delivery_subtab == sub;
            icon_strip = icon_strip.child(icon_button(
                a,
                SharedString::from(format!("deliv-sub-{}", sub.label())),
                sub.icon(),
                sub.label(),
                active,
                false,
                cx.listener(move |app, _, window, cx| {
                    app.delivery_subtab = sub;
                    app.load_delivery_deep_data(window, cx);
                    cx.notify();
                }),
            ));
        }
        let tab_strip = div()
            .flex_none()
            .px(s.inset_sm())
            .py(px(4.))
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(icon_strip)
            .child(
                Text::new(a, self.delivery_subtab.label())
                    .role(TextRole::Caption)
                    .medium(true)
                    .muted(true),
            );

        let mut body = div()
            .id("ext-delivery-deep-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        match self.delivery_subtab {
            DeliverySubtab::Overview => {
                let vcs = self.active_session.vcs.as_ref();
                let goal = self.active_session.goal.as_ref();
                let props = PropertyPanel::new(a)
                    .title("Mission Overview & Git Delivery")
                    .property(
                        "Goal",
                        goal.and_then(|g| g.goal.clone())
                            .unwrap_or_else(|| "No active /goal".into()),
                    )
                    .property(
                        "Branch",
                        vcs.and_then(|v| v.branch.clone())
                            .unwrap_or_else(|| "—".into()),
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
                    .property("Tasks", self.active_session.todos.len().to_string())
                    .property("Worktrees", self.worktrees.len().to_string());
                body = body.child(props).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(s.gap_sm())
                        .child(
                            Button::new(a, "btn-deliv-review", "Open Review Changes")
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.open_inspector_ext(InspectorTab::Review, window, cx);
                                })),
                        )
                        .child(
                            Button::new(a, "btn-deliv-pr", "Run PR Review Agent")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.create_session_in(None, Some("review"), window, cx);
                                })),
                        )
                        .child(
                            Button::new(a, "btn-deliv-refresh", "Refresh All")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.load_inspector_tab_data(InspectorTab::Delivery, window, cx);
                                    app.load_delivery_deep_data(window, cx);
                                })),
                        ),
                );
            }
            DeliverySubtab::Artifacts => {
                body = body.child(Eyebrow::new(a, "Published Session Artifacts"));
                if self.active_session.artifacts.is_empty() {
                    body = body.child(
                        Text::new(a, "No artifacts published in this session yet.")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, art) in self.active_session.artifacts.iter().enumerate() {
                        body = body.child(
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
                                    c.child(
                                        Text::new(a, format!("#{idx} · {path}"))
                                            .role(TextRole::Code)
                                            .muted(true),
                                    )
                                }),
                        );
                    }
                }
            }
            DeliverySubtab::Resources => {
                let runs = self
                    .harnesses
                    .as_ref()
                    .map(|h| h.runs.len())
                    .unwrap_or(0);
                let workers = self
                    .workers
                    .as_ref()
                    .map(|w| w.workers.len())
                    .unwrap_or(0);
                body = body.child(
                    PropertyPanel::new(a)
                        .title("Linked Execution Resources")
                        .property("ACP Harness Runs", runs.to_string())
                        .property("Fleet Workers", workers.to_string())
                        .property("Managed Worktrees", self.worktrees.len().to_string()),
                );
            }
            DeliverySubtab::Skills => {
                body = body.child(Eyebrow::new(a, "Workspace Skills"));
                if self.skills.is_empty() {
                    body = body.child(
                        Text::new(a, "No workspace skills discovered.")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, skill) in self.skills.iter().enumerate() {
                        let sname = skill.name.clone();
                        body = body.child(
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
                                            .child(
                                                Text::new(a, skill.name.clone())
                                                    .role(TextRole::Caption)
                                                    .medium(true),
                                            )
                                            .when_some(skill.description.clone(), |col, d| {
                                                col.child(
                                                    Text::new(a, truncate_chars(&d, 64))
                                                        .role(TextRole::Caption)
                                                        .muted(true),
                                                )
                                            }),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("deliv-load-skill-{idx}")),
                                            "Load into session",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            if let Some(sid) = app.selected_session_id.clone() {
                                                let client = app.client.clone();
                                                let name = sname.clone();
                                                app.runtime.spawn(async move {
                                                    let _ = client
                                                        .session_load_skill(&sid, &name)
                                                        .await;
                                                });
                                                app.status_banner =
                                                    Some(format!("Loaded skill `{sname}` into session."));
                                                cx.notify();
                                            }
                                        })),
                                    ),
                            ),
                        );
                    }
                }
            }
            DeliverySubtab::Monitors => {
                body = body.child(Eyebrow::new(a, "Active Session Monitors"));
                if self.active_session.monitors.is_empty() {
                    body = body.child(
                        Text::new(a, "No monitors active in this session.")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, m) in self.active_session.monitors.iter().enumerate() {
                        let mid = m.id.clone();
                        body = body.child(
                            Card::new(a).child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        Text::new(a, m.name.clone().unwrap_or_else(|| m.id.clone()))
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("deliv-mon-cancel-{idx}")),
                                            "Cancel",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            if let Some(sid) = app.selected_session_id.clone() {
                                                let client = app.client.clone();
                                                let m_id = mid.clone();
                                                app.runtime.spawn(async move {
                                                    let _ = client.cancel_monitor(&sid, &m_id).await;
                                                });
                                                app.load_inspector_tab_data(
                                                    InspectorTab::Execution,
                                                    window,
                                                    cx,
                                                );
                                            }
                                        })),
                                    ),
                            ),
                        );
                    }
                }
            }
            DeliverySubtab::Hooks => {
                let dir_trust = self.active_directory(cx);
                let dir_revoke = dir_trust.clone();
                body = body
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Eyebrow::new(a, "Workspace Hooks Trust"))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(a, "btn-hooks-trust", "Trust Hooks")
                                            .variant(ButtonVariant::Primary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                let client = app.client.clone();
                                                let d = dir_trust.clone();
                                                app.runtime.spawn(async move {
                                                    let _ = client.trust_hook(&d).await;
                                                });
                                                app.status_banner =
                                                    Some("Trusted workspace hooks.".into());
                                                app.load_delivery_deep_data(window, cx);
                                            })),
                                    )
                                    .child(
                                        Button::new(a, "btn-hooks-revoke", "Revoke")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                let client = app.client.clone();
                                                let d = dir_revoke.clone();
                                                app.runtime.spawn(async move {
                                                    let _ = client.revoke_hook(&d).await;
                                                });
                                                app.status_banner =
                                                    Some("Revoked workspace hooks trust.".into());
                                                app.load_delivery_deep_data(window, cx);
                                            })),
                                    ),
                            ),
                    )
                    .child(match &self.workspace_hooks {
                        Some(v) => CodeBlock::new(
                            a,
                            "deliv-hooks-json",
                            serde_json::to_string_pretty(v)
                                .unwrap_or_default()
                                .chars()
                                .take(3000)
                                .collect::<String>(),
                        )
                        .into_any_element(),
                        None => Text::new(a, "No workspace hooks configured.")
                            .role(TextRole::Caption)
                            .muted(true)
                            .into_any_element(),
                    });
            }
            DeliverySubtab::Automations => {
                let list = if !self.session_automations.is_empty() {
                    &self.session_automations
                } else {
                    &self.automations
                };
                body = body.child(Eyebrow::new(a, format!("Automations ({})", list.len())));
                if list.is_empty() {
                    body = body.child(
                        Text::new(a, "No automations configured for this session.")
                            .role(TextRole::Caption)
                            .muted(true),
                    );
                } else {
                    for (idx, auto) in list.iter().enumerate() {
                        let aid_toggle = auto.id.clone();
                        let aid_del = auto.id.clone();
                        let is_enabled = auto.enabled.unwrap_or(true);
                        let next_enabled = !is_enabled;
                        body = body.child(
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
                                            .child(
                                                Text::new(
                                                    a,
                                                    auto.name
                                                        .clone()
                                                        .unwrap_or_else(|| auto.id.clone()),
                                                )
                                                .role(TextRole::Caption)
                                                .medium(true),
                                            )
                                            .when_some(auto.schedule.clone(), |c, sch| {
                                                c.child(
                                                    Text::new(a, sch)
                                                        .role(TextRole::Code)
                                                        .muted(true),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(4.))
                                            .child(
                                                Button::new(
                                                    a,
                                                    SharedString::from(format!(
                                                        "deliv-auto-tog-{idx}"
                                                    )),
                                                    if is_enabled { "Pause" } else { "Resume" },
                                                )
                                                .variant(ButtonVariant::Secondary)
                                                .size(ControlSize::Sm)
                                                .on_click(cx.listener(move |app, _, window, cx| {
                                                    if let Some(sid) =
                                                        app.selected_session_id.clone()
                                                    {
                                                        let client = app.client.clone();
                                                        let id = aid_toggle.clone();
                                                        app.runtime.spawn(async move {
                                                            let _ = client
                                                                .control_session_automation(
                                                                    &sid,
                                                                    &id,
                                                                    next_enabled,
                                                                )
                                                                .await;
                                                        });
                                                        app.load_delivery_deep_data(window, cx);
                                                    }
                                                })),
                                            )
                                            .child(icon_button(
                                                a,
                                                SharedString::from(format!("deliv-auto-rm-{idx}")),
                                                RcIcon::Trash,
                                                "Remove automation",
                                                false,
                                                false,
                                                cx.listener(move |app, _, window, cx| {
                                                    if let Some(sid) =
                                                        app.selected_session_id.clone()
                                                    {
                                                        let client = app.client.clone();
                                                        let id = aid_del.clone();
                                                        app.runtime.spawn(async move {
                                                            let _ = client
                                                                .remove_session_automation(
                                                                    &sid, &id,
                                                                )
                                                                .await;
                                                        });
                                                        app.load_delivery_deep_data(window, cx);
                                                    }
                                                }),
                                            )),
                                    ),
                            ),
                        );
                    }
                }
            }
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(tab_strip)
            .child(body)
            .into_any_element()
    }

    /// Deep Review panel: 3 modes (`Last Turn` | `Git` | `Branch`), Unified/Split toggle, Init Git, inline comments.
    pub fn render_review_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let rev_weak = cx.entity().downgrade();
        let mode_items: Vec<GhostMenuItem> = [
            ReviewDiffMode::LastTurn,
            ReviewDiffMode::Git,
            ReviewDiffMode::Branch,
        ]
        .into_iter()
        .map(|m| {
            let w = rev_weak.clone();
            let mark = if self.review_diff_mode == m {
                "✓ "
            } else {
                ""
            };
            GhostMenuItem::new(format!("{mark}{}", m.label()), move |window, cx| {
                let _ = w.update(cx, |app, cx| {
                    app.switch_review_mode(m, window, cx);
                });
            })
        })
        .collect();

        let mode_bar = div()
            .flex_none()
            .px(s.inset_sm())
            .py(px(4.))
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(ghost_chip_dropdown(
                a,
                "rev-mode-select",
                None,
                Some(RcIcon::Review),
                self.review_diff_mode.label(),
                true,
                true,
                "Switch diff source (Last turn / Git / Branch)",
                Anchor::TopLeft,
                mode_items,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(icon_button(
                        a,
                        "rev-unified-btn",
                        RcIcon::DiffUnified,
                        "Unified diff view",
                        !self.review_split_mode,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_split_mode = false;
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "rev-split-toggle",
                        RcIcon::DiffSplit,
                        "Split side-by-side diff view",
                        self.review_split_mode,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_split_mode = true;
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "rev-refresh-btn",
                        RcIcon::Refresh,
                        "Refresh diff",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            let mode = app.review_diff_mode;
                            app.switch_review_mode(mode, window, cx);
                        }),
                    )),
            );

        let mut root = div()
            .id("ext-review-deep-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        if self.active_session.diffs.is_empty() {
            let dir_init = self.active_directory(cx);
            root = root
                .child(
                    EmptyState::new(a, "ext-review-empty", "No file changes in this view")
                        .description(
                            "Switch between Last turn, Git uncommitted, and Branch diff, or initialize Git.",
                        ),
                )
                .child(
                    div().flex().justify_center().child(
                        Button::new(a, "btn-rev-init-git", "Initialize Git Repository")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                let client = app.client.clone();
                                let d = dir_init.clone();
                                app.runtime.spawn(async move {
                                    let _ = client.vcs_init(&d).await;
                                });
                                app.status_banner = Some("Requested git init in workspace.".into());
                                app.switch_review_mode(ReviewDiffMode::Git, window, cx);
                            })),
                    ),
                );
            return div()
                .size_full()
                .flex()
                .flex_col()
                .child(mode_bar)
                .child(root)
                .into_any_element();
        }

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
                Button::new(
                    a,
                    SharedString::from(format!("rev-file-{idx}")),
                    format!(
                        "{} (+{} -{})",
                        directory_basename(&d.file),
                        d.additions,
                        d.deletions
                    ),
                )
                .variant(if is_sel {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, _, cx| {
                    app.active_session.selected_diff_file = Some(f.clone());
                    cx.notify();
                })),
            );
        }
        root = root.child(file_chips);

        if let Some(sel) = selected_file.as_deref()
            && let Some(diff_item) = self.active_session.diffs.iter().find(|d| d.file == sel)
        {
            let file_for_comment = diff_item.file.clone();
            let (parsed, _truncated) = parse_unified_patch(&diff_item.patch, 260);
            if self.review_split_mode {
                let mut left_col = div().flex_1().min_w_0().flex().flex_col().gap(px(1.));
                let mut right_col = div().flex_1().min_w_0().flex().flex_col().gap(px(1.));
                for line in &parsed {
                    match line {
                        DiffLine::Removed(text) => {
                            left_col = left_col.child(
                                div()
                                    .px(px(6.))
                                    .bg(p.danger.gpui().opacity(0.14))
                                    .child(Text::new(a, text.clone()).role(TextRole::Code)),
                            );
                            right_col = right_col.child(div().h(px(18.)));
                        }
                        DiffLine::Added(text) => {
                            left_col = left_col.child(div().h(px(18.)));
                            right_col = right_col.child(
                                div()
                                    .px(px(6.))
                                    .bg(p.success.gpui().opacity(0.14))
                                    .child(Text::new(a, text.clone()).role(TextRole::Code)),
                            );
                        }
                        DiffLine::Context(text) => {
                            left_col = left_col.child(
                                div().px(px(6.)).child(
                                    Text::new(a, text.clone()).role(TextRole::Code).muted(true),
                                ),
                            );
                            right_col = right_col.child(
                                div().px(px(6.)).child(
                                    Text::new(a, text.clone()).role(TextRole::Code).muted(true),
                                ),
                            );
                        }
                    }
                }
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(left_col)
                            .child(div().w(px(1.)).bg(p.border.gpui()))
                            .child(right_col),
                    ),
                );
            } else {
                root = root.child(Diff::new(a, parsed));
            }

            // Inline review comment bar attaching straight to ComposerCommentChips
            root = root.child(
                div()
                    .flex()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(div().flex_1().min_w_0().child(a.field(
                        "rev-inline-comment",
                        &self.review_comment_input,
                        "Add review comment on this file (attaches to composer)…",
                    )))
                    .child(
                        Button::new(a, "btn-rev-add-comment", "Attach Comment")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.add_review_comment(file_for_comment.clone(), window, cx);
                            })),
                    ),
            );
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(mode_bar)
            .child(root)
            .into_any_element()
    }

    /// Renders a VT100/ANSI color-aware terminal surface using 100% DS tokens + `Ctrl+C`/`Ctrl+D`.
    pub fn render_vt100_terminal_block(
        &self,
        a: &Appearance,
        raw_output: &str,
    ) -> AnyElement {
        let p = a.palette();
        let parsed = parse_vt100_lines(raw_output, 250);
        let mut col = div()
            .id("vt100-screen-scroll")
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll()
            .rounded(a.radius())
            .bg(p.sunken.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.));

        if parsed.is_empty() || (parsed.len() == 1 && parsed[0].spans.is_empty()) {
            col = col.child(
                Text::new(a, "Terminal ready — type input below or launch a PTY session.")
                    .role(TextRole::Code)
                    .muted(true),
            );
        } else {
            for line in parsed {
                if line.spans.is_empty() {
                    col = col.child(div().h(px(14.)));
                    continue;
                }
                let mut row = div().flex().flex_wrap().items_baseline();
                for span in line.spans {
                    let fg = match span.tone {
                        AnsiTone::Normal => p.ink.gpui(),
                        AnsiTone::Bold => p.ink.gpui(),
                        AnsiTone::Muted => p.muted.gpui(),
                        AnsiTone::Success => p.success.gpui(),
                        AnsiTone::Warning => a.series_color(SeriesRole::Five).gpui(),
                        AnsiTone::Danger => p.danger.gpui(),
                        AnsiTone::Info => a.series_color(SeriesRole::Two).gpui(),
                        AnsiTone::Accent => p.primary.gpui(),
                    };
                    row = row.child(
                        div()
                            .font_family(a.mono_family())
                            .text_size(a.text_size(TextRole::Code))
                            .font_weight(if span.tone == AnsiTone::Bold {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(fg)
                            .child(span.text),
                    );
                }
                col = col.child(row);
            }
        }
        col.into_any_element()
    }

    /// Compact icon-only Open-in-App SplitButton (`[📁 ⌄]`) matching `gui-extensions/src/file/open-in-app.tsx`.
    pub fn render_open_in_app_menu(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let dir = self.active_directory(cx);
        let weak = cx.entity().downgrade();
        let apps: &[(&str, &str)] = &[
            ("explorer", "Open in File Explorer"),
            ("vscode", "Open in VS Code"),
            ("cursor", "Open in Cursor"),
            ("zed", "Open in Zed"),
            ("powershell", "Open in PowerShell"),
        ];
        let mut actions: Vec<GhostMenuItem> = apps
            .iter()
            .map(|&(id, label)| {
                let w = weak.clone();
                let d = dir.clone();
                GhostMenuItem::new(label, move |_, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.open_path_in_app(id, &d, cx);
                    });
                })
            })
            .collect();
        actions.push(GhostMenuItem::new("Copy Directory Path", {
            let w = weak.clone();
            let d = dir.clone();
            move |_, cx| {
                let _ = w.update(cx, |app, cx| {
                    app.copy_text(d.clone(), "Directory path", cx);
                });
            }
        }));

        div()
            .flex()
            .items_center()
            .rounded(a.radius())
            .border_1()
            .border_color(p.border.gpui())
            .bg(p.raised.gpui())
            .child(icon_button(
                a,
                "wb-open-folder-default",
                RcIcon::Folder,
                "Open project directory in File Explorer",
                false,
                false,
                cx.listener(|app, _, _, cx| {
                    app.open_active_directory_in_os(cx);
                }),
            ))
            .child(div().w(px(1.)).h(px(16.)).bg(p.border.gpui()))
            .child(ghost_icon_dropdown(
                a,
                "wb-open-in-app-dd",
                RcIcon::ChevronDown,
                "Open in VS Code, Cursor, Zed, PowerShell, or copy path",
                Anchor::TopRight,
                actions,
            ))
            .into_any_element()
    }

    /// Renders Rich Artifact Preview for Markdown / CSV / JSON / Code in the File viewer.
    pub fn render_rich_file_preview(
        &self,
        a: &Appearance,
        path: &str,
        content: &str,
    ) -> AnyElement {
        let lower = path.to_lowercase();
        if lower.ends_with(".md") || lower.ends_with(".markdown") {
            return Card::new(a)
                .child(render_markdown_body(a, "file-md-preview", content))
                .into_any_element();
        }
        if lower.ends_with(".csv") || lower.ends_with(".tsv") {
            let sep = if lower.ends_with(".tsv") { '\t' } else { ',' };
            let mut table = div().flex().flex_col().gap(px(4.));
            for (r_idx, line) in content.lines().take(50).enumerate() {
                let mut row = div().flex().gap(px(8.));
                for cell in line.split(sep).take(12) {
                    row = row.child(
                        div().w(px(110.)).overflow_hidden().child(
                            Text::new(a, truncate_chars(cell.trim(), 22))
                                .role(TextRole::Caption)
                                .medium(r_idx == 0),
                        ),
                    );
                }
                table = table.child(row);
            }
            return Card::new(a).child(table).into_any_element();
        }
        if lower.ends_with(".json")
            && let Ok(val) = serde_json::from_str::<Value>(content)
            && let Ok(pretty) = serde_json::to_string_pretty(&val)
        {
            return CodeBlock::new(a, "file-json-preview", pretty).into_any_element();
        }
        CodeBlock::new(
            a,
            "file-code-preview",
            content.chars().take(24_000).collect::<String>(),
        )
        .into_any_element()
    }

    /// Deep Details panel: Move idle session across Worktrees + MCP / Plugins / Skills / LSP services.
    pub fn render_details_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let current = self
            .selected_session_id
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id));
        let mut root = div()
            .id("ext-details-deep-scroll")
            .size_full()
            .overflow_y_scroll()
            .p(s.inset_md())
            .flex()
            .flex_col()
            .gap(s.gap_md());

        if let Some(ses) = current {
            let sid = ses.id.clone();
            let weak = cx.entity().downgrade();
            let mut move_actions: Vec<GhostMenuItem> = self
                .worktrees
                .iter()
                .map(|wt| {
                    let w = weak.clone();
                    let s_id = sid.clone();
                    let target = wt.path.clone();
                    let label = wt
                        .branch
                        .clone()
                        .unwrap_or_else(|| directory_basename(&wt.path));
                    GhostMenuItem::new(format!("Move to worktree: {label}"), move |window, cx| {
                        let _ = w.update(cx, |app, cx| {
                            let client = app.client.clone();
                            let s = s_id.clone();
                            let d = target.clone();
                            app.runtime.spawn(async move {
                                let _ = client.move_session(&s, &d).await;
                            });
                            app.status_banner = Some(format!("Requested move to {target}."));
                            app.reload_active_session(s_id.clone(), window, cx);
                        });
                    })
                })
                .collect();
            if move_actions.is_empty() {
                move_actions.push(GhostMenuItem::new("No other worktrees available", |_, _| {}));
            }

            root = root.child(
                PropertyPanel::new(a)
                    .title("Session & Workspace")
                    .property("Title", session_display_title(ses))
                    .property("Session ID", ses.id.clone())
                    .property("Directory", ses.location.directory.clone())
                    .property("Agent", ses.agent.clone().unwrap_or_else(|| "build".into())),
            );
            root = root.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(ghost_chip_dropdown(
                        a,
                        "details-move-wt",
                        None,
                        Some(RcIcon::Worktree),
                        "Move to worktree",
                        true,
                        false,
                        "Move idle session to another worktree",
                        Anchor::TopLeft,
                        move_actions,
                    ))
                    .child(
                        Button::new(a, "btn-det-export", "Export JSON")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.export_active_session(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-det-share", "Share Link")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.share_active_session(window, cx);
                            })),
                    ),
            );
        }

        // Server Services Overview: MCP, Plugins, Skills, LSP
        root = root.child(Eyebrow::new(
            a,
            format!(
                "Server Services · {} MCP · {} Plugins · {} Skills",
                self.mcp_servers.len(),
                self.server_plugins.len(),
                self.skills.len()
            ),
        ));
        for (idx, srv) in self.mcp_servers.iter().take(12).enumerate() {
            let name = srv.name.clone();
            let connected = srv.status_label() == "connected";
            root = root.child(
                Card::new(a).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    StatusIndicator::new(a, srv.status_label()).tone(if connected {
                                        Tone::Success
                                    } else {
                                        Tone::Neutral
                                    }),
                                )
                                .child(Text::new(a, srv.name.clone()).role(TextRole::Caption)),
                        )
                        .child(
                            Button::new(
                                a,
                                SharedString::from(format!("det-mcp-tog-{idx}")),
                                if connected { "Disconnect" } else { "Connect" },
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.mcp_connect_toggle(name.clone(), !connected, window, cx);
                            })),
                        ),
                ),
            );
        }

        root.into_any_element()
    }

    /// `window.bottom` Debug Performance & Live SSE Metrics Strip (matching `gui-extensions/src/debug/bar.tsx`).
    pub fn render_debug_bottom_bar(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if !self.debug_bar_open {
            return div().into_any_element();
        }
        let p = a.palette();
        div()
            .id("window-bottom-debug-bar")
            .flex_none()
            .h(px(26.))
            .px(px(10.))
            .border_t_1()
            .border_color(p.border.gpui())
            .bg(p.sunken.gpui())
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        StatusIndicator::new(
                            a,
                            if self.sse_connected { "SSE Live" } else { "SSE Offline" },
                        )
                        .tone(if self.sse_connected {
                            Tone::Success
                        } else {
                            Tone::Warning
                        }),
                    )
                    .child(
                        Text::new(a, format!("Events: {}", self.sse_seq))
                            .role(TextRole::Code)
                            .muted(true),
                    )
                    .child(
                        Text::new(a, format!("Active: {}", self.active_sessions.len()))
                            .role(TextRole::Code)
                            .muted(true),
                    )
                    .child(
                        Text::new(
                            a,
                            format!("Sessions: {} · Models: {}", self.sessions.len(), self.models.len()),
                        )
                        .role(TextRole::Code)
                        .muted(true),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        Button::new(a, "dbg-bar-open-tab", "SSE Inspector")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.open_inspector_ext(InspectorTab::Debug, window, cx);
                            })),
                    )
                    .child(icon_button(
                        a,
                        "dbg-bar-close",
                        RcIcon::Close,
                        "Hide debug bar",
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.debug_bar_open = false;
                            cx.notify();
                        }),
                    )),
            )
            .into_any_element()
    }
}
