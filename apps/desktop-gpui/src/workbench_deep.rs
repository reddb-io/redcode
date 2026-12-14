//! Wave 3 — Deep Real Workbench Extensions matching `packages/gui-extensions/src/`:
//! - `delivery`: 7 sub-tabs (`overview`, `artifacts`, `resources`, `skills`, `monitors`, `hooks`, `automations`)
//! - `review`: 3 modes (`lastTurn`, `git`, `branch`), Unified/Split side-by-side diff, Init Git, inline comments
//! - `file`: Dual-tab (`All` | `Changes`), Open-in-App (`Explorer`/`VS Code`/`Cursor`/`Zed`/`PowerShell`), Rich Artifact Preview
//! - `terminal`: Real VT100/ANSI SGR-colored screen renderer (`vt100.rs`) + `Ctrl+C`/`Ctrl+D` + multi-tab PTY
//! - `details`: Move session to worktree + MCP/Plugins/Skills/LSP service panel
//! - `debug`: `window.bottom` live performance & SSE metrics strip.

use crate::app::RedcodeDesktop;
use crate::diff::build_diff_files;
use crate::icons::{
    GhostMenuItem, RcIcon, ghost_chip_dropdown, ghost_chip_dropdown_with_suffix_lazy,
    ghost_icon_dropdown, icon_button,
};
use crate::markdown::render_markdown_body;
use crate::state::{
    ConnectionState, InspectorTab, directory_basename, session_display_title, truncate_chars,
};
use crate::vt100::{
    AnsiTone, DEFAULT_SCROLLBACK_LIMIT, DEFAULT_TERM_COLS, DEFAULT_TERM_ROWS, KeyModifiers,
    encode_key_to_pty, parse_vt100_screen_cached,
};
use redcode_app::gui_extensions::pairing::routes::{PairingRoute, RouteKind, pairing_routes};
use redcode_app::util::artifact::{ArtifactKind, artifact_kind};
use redcode_app::util::monitor_label::{MonitorDescriptor, monitor_label};
use redcode_app::util::redact::{contains_secret, redact, redact_deep, redact_url};
use reddb_design_system_gpui::{
    Appearance, ControlSize, SeriesRole, TextRole,
    app::PropertyPanel,
    base::{
        Badge, Button, ButtonVariant, Card, CodeBlock, EmptyState, Eyebrow, StatusIndicator,
        Switch, Text, Tone,
    },
    gpui::{
        component::diff::{
            Diff, DiffAnnotation, DiffChangeIndicator, DiffHoverHighlight, DiffLinePosition,
            DiffMode, DiffSide,
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use serde_json::Value;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub(crate) fn fingerprint_diffs(diffs: &[redcode_client::FileDiffInfo]) -> u64 {
    let mut h = DefaultHasher::new();
    diffs.len().hash(&mut h);
    for d in diffs {
        d.file.hash(&mut h);
        d.status.hash(&mut h);
        d.additions.hash(&mut h);
        d.deletions.hash(&mut h);
        d.patch.hash(&mut h);
    }
    h.finish()
}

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
            Self::Git => "working",
            Self::Branch => "branch",
        }
    }
}

/// Redacts recognized secret tokens, credentials, and query secrets from text output.
fn redact_text_preview(text: &str) -> String {
    crate::engine::redact_sensitive_text(text)
}

/// Pretty-prints a JSON value with deep secret redaction and bounded character length.
/// Returns `(redacted_pretty_json, secrets_were_redacted)`.
fn redact_json_preview(value: &Value, max_chars: usize) -> (String, bool) {
    let raw = serde_json::to_string_pretty(value).unwrap_or_default();
    let redacted_value = redact_deep(value);
    let safe = redact(&serde_json::to_string_pretty(&redacted_value).unwrap_or_default());
    let had_secret = safe != raw || contains_secret(&raw);
    let truncated: String = safe.chars().take(max_chars).collect();
    (truncated, had_secret)
}

/// Formats a compact, ANSI-stripped, secret-redacted monitor display label via `redcode_app`.
fn format_monitor_display_label(id: &str, name: Option<&str>, summary: Option<&str>) -> String {
    let command = summary
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| name.map(str::trim).filter(|v| !v.is_empty()))
        .unwrap_or("");
    monitor_label(MonitorDescriptor { id, command })
}

/// Classifies reachable server pairing routes via `redcode_app::gui_extensions::pairing::routes`.
fn classify_reachable_routes(urls: &[String], custom: &str) -> Vec<PairingRoute> {
    pairing_routes(urls, custom)
}

fn route_kind_badge(kind: RouteKind) -> (&'static str, Tone) {
    match kind {
        RouteKind::Custom => ("Custom", Tone::Info),
        RouteKind::Local => ("Local LAN", Tone::Success),
        RouteKind::Vpn => ("Mesh VPN", Tone::Warning),
        RouteKind::Other => ("Public", Tone::Neutral),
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
            Ok(_) => {
                self.status_banner = Some(format!(
                    "Opened {} in {app_id}.",
                    redact_text_preview(path)
                ));
            }
            Err(err) => {
                self.status_banner = Some(format!(
                    "Could not launch {app_id}: {}",
                    redact_text_preview(&err.to_string())
                ));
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
        self.review_source = None;
        self.review_pending_range = None;
        if self.review_diff_mode != mode {
            self.active_session.diffs.clear();
        }
        self.review_diff_mode = mode;
        self.refresh_review(window,cx);
    }

    pub(crate) fn refresh_review(&mut self, window:&mut Window,cx:&mut Context<Self>) {
        let mode=self.review_diff_mode;
        self.review_epoch=self.review_epoch.wrapping_add(1);
        let epoch=self.review_epoch;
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
                    if app.generation == generation && app.review_epoch == epoch {
                        app.active_session.diffs = diffs;
                        app.notify_workbench(cx);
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

    fn collect_pairing_routes(&self) -> Vec<PairingRoute> {
        let mut urls: Vec<String> = match &self.connection {
            ConnectionState::Connected(info) => info.urls.clone(),
            _ => Vec::new(),
        };
        let endpoint_url = self.client.endpoint().url.clone();
        if !endpoint_url.is_empty() && !urls.contains(&endpoint_url) {
            urls.push(endpoint_url);
        }
        let custom = self
            .active_session
            .remote_access
            .as_ref()
            .and_then(|r| r.url.as_deref())
            .unwrap_or("");
        classify_reachable_routes(&urls, custom)
    }

    /// 7-Subtab Delivery Mission Control (`overview`, `artifacts`, `resources`, `skills`, `monitors`, `hooks`, `automations`).
    pub fn render_delivery_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let mut icon_strip = div().h_full().flex().items_center().gap(px(2.));
        for sub in DeliverySubtab::ALL {
            let active = self.delivery_subtab == sub;
            icon_strip = icon_strip.child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .border_b_2()
                    .border_color(if active {
                        p.ink.gpui()
                    } else {
                        transparent_black()
                    })
                    .child(icon_button(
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
                    )),
            );
        }
        let tab_strip = div()
            .flex_none()
            .h(px(36.))
            .px(s.inset_sm())
            .border_b_1()
            .border_color(p.border.gpui())
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(icon_strip)
            .child(
                Badge::new(a, "deliv-active-subtab", self.delivery_subtab.label())
                    .tone(Tone::Neutral),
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
                let goal_text = goal
                    .and_then(|g| g.goal.as_deref())
                    .map(redact_text_preview)
                    .unwrap_or_else(|| "No active /goal".into());
                let branch_text = vcs
                    .and_then(|v| v.branch.as_deref())
                    .map(redact_text_preview)
                    .unwrap_or_else(|| "—".into());
                let props = PropertyPanel::new(a)
                    .title("Mission Overview & Git Delivery")
                    .property("Goal", goal_text)
                    .property("Branch", branch_text)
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
                        let raw_title = art
                            .title
                            .as_deref()
                            .or(art.name.as_deref())
                            .unwrap_or(&art.id);
                        let safe_title = redact_text_preview(raw_title);
                        let kind_label = art
                            .path
                            .as_deref()
                            .map(|path| artifact_kind(path).as_str().to_owned())
                            .or_else(|| art.kind.clone())
                            .unwrap_or_else(|| "artifact".to_owned());
                        let safe_path = art.path.as_deref().map(redact_text_preview);
                        let open_path = art.path.clone();
                        body = body.child(
                            Card::new(a)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(s.gap_sm())
                                        .child(
                                            Text::new(a, safe_title)
                                                .role(TextRole::Body)
                                                .medium(true),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.))
                                                .child(
                                                    Badge::new(
                                                        a,
                                                        SharedString::from(format!(
                                                            "deliv-art-kind-{idx}"
                                                        )),
                                                        kind_label,
                                                    )
                                                    .tone(Tone::Info),
                                                )
                                                .when_some(open_path, |r, p_open| {
                                                    r.child(
                                                        Button::new(
                                                            a,
                                                            SharedString::from(format!(
                                                                "deliv-art-open-{idx}"
                                                            )),
                                                            "Preview",
                                                        )
                                                        .variant(ButtonVariant::Ghost)
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(
                                                            move |app, _, window, cx| {
                                                                app.open_inspector_ext(
                                                                    InspectorTab::File,
                                                                    window,
                                                                    cx,
                                                                );
                                                                app.open_file_in_tab(
                                                                    p_open.clone(),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        )),
                                                    )
                                                }),
                                        ),
                                )
                                .when_some(safe_path, |c, path| {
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
                let routes = self.collect_pairing_routes();
                body = body.child(
                    PropertyPanel::new(a)
                        .title("Linked Execution Resources")
                        .property("ACP Harness Runs", runs.to_string())
                        .property("Fleet Workers", workers.to_string())
                        .property("Managed Worktrees", self.worktrees.len().to_string())
                        .property("Reachable Pairing Routes", routes.len().to_string()),
                );

                body = body.child(Eyebrow::new(a, "Reachable Pairing Routes"));
                if routes.is_empty() {
                    body = body.child(
                        Text::new(
                            a,
                            "Server is currently reachable on loopback only. Enable remote access or bind a LAN/VPN address to pair other devices.",
                        )
                        .role(TextRole::Caption)
                        .muted(true),
                    );
                } else {
                    for (idx, route) in routes.iter().enumerate() {
                        let (kind_label, tone) = route_kind_badge(route.kind);
                        let safe_url = redact_url(&route.url);
                        let copy_url = safe_url.clone();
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
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Badge::new(
                                                    a,
                                                    SharedString::from(format!(
                                                        "deliv-route-kind-{idx}"
                                                    )),
                                                    kind_label,
                                                )
                                                .tone(tone),
                                            )
                                            .child(
                                                Text::new(a, safe_url)
                                                    .role(TextRole::Code)
                                                    .muted(true),
                                            ),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("deliv-route-copy-{idx}")),
                                            "Copy",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, _, cx| {
                                            app.copy_text(copy_url.clone(), "Pairing route", cx);
                                        })),
                                    ),
                            ),
                        );
                    }
                }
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
                        let safe_desc = skill
                            .description
                            .as_deref()
                            .map(|d| truncate_chars(&redact_text_preview(d), 64));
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
                                                Text::new(a, redact_text_preview(&skill.name))
                                                    .role(TextRole::Caption)
                                                    .medium(true),
                                            )
                                            .when_some(safe_desc, |col, d| {
                                                col.child(
                                                    Text::new(a, d)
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
                                                app.status_banner = Some(format!(
                                                    "Loaded skill `{sname}` into session."
                                                ));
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
                        let display = format_monitor_display_label(
                            &m.id,
                            m.name.as_deref(),
                            m.summary.as_deref(),
                        );
                        let status_text = m
                            .status
                            .clone()
                            .unwrap_or_else(|| "active".to_owned());
                        let status_tone = match status_text.to_ascii_lowercase().as_str() {
                            "active" | "running" | "watching" => Tone::Success,
                            "error" | "failed" => Tone::Danger,
                            _ => Tone::Neutral,
                        };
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
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Text::new(a, display)
                                                    .role(TextRole::Caption)
                                                    .medium(true),
                                            )
                                            .child(
                                                Badge::new(
                                                    a,
                                                    SharedString::from(format!(
                                                        "deliv-mon-st-{idx}"
                                                    )),
                                                    status_text,
                                                )
                                                .tone(status_tone),
                                            ),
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
                let hooks_preview = self
                    .workspace_hooks
                    .as_ref()
                    .map(|v| redact_json_preview(v, 3000));
                let hooks_had_secret = hooks_preview
                    .as_ref()
                    .is_some_and(|(_, redacted)| *redacted);
                body = body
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
                                    .gap(px(6.))
                                    .child(Eyebrow::new(a, "Workspace Hooks Trust"))
                                    .when(hooks_had_secret, |row| {
                                        row.child(
                                            Badge::new(a, "deliv-hooks-redacted", "Secrets redacted")
                                                .tone(Tone::Warning),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(a, "btn-hooks-import-claude", "Import Claude Hooks")
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                app.import_claude_hooks_action(window, cx);
                                            })),
                                    )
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
                    .child(match hooks_preview {
                        Some((pretty, _)) => CodeBlock::new(a, "deliv-hooks-json", pretty)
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
                body = body
                    .child(
                        Card::new(a)
                            .child(Eyebrow::new(a, "Quick Create Automation"))
                            .child(a.field(
                                "deliv-auto-name",
                                &self.automation_name_input,
                                "Automation name",
                            ))
                            .child(a.field(
                                "deliv-auto-sched",
                                &self.automation_schedule_input,
                                "Cron schedule",
                            ))
                            .child(a.field(
                                "deliv-auto-prompt",
                                &self.automation_prompt_input,
                                "Prompt to run",
                            ))
                            .child(
                                Button::new(a, "deliv-auto-create", "+ Create Automation")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.create_automation_from_inputs(window, cx);
                                    })),
                            ),
                    )
                    .child(Eyebrow::new(a, format!("Automations ({})", list.len())));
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
                        let safe_name = redact_text_preview(
                            auto.name.as_deref().unwrap_or(&auto.id),
                        );
                        let safe_schedule = auto.schedule.as_deref().map(redact_text_preview);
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
                                                Text::new(a, safe_name)
                                                    .role(TextRole::Caption)
                                                    .medium(true),
                                            )
                                            .when_some(safe_schedule, |c, sch| {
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
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Switch::new(
                                                    a,
                                                    SharedString::from(format!(
                                                        "deliv-auto-tog-{idx}"
                                                    )),
                                                    if is_enabled { "Enabled" } else { "Paused" },
                                                    is_enabled,
                                                )
                                                .on_change(cx.listener(
                                                    move |app, checked: &bool, window, cx| {
                                                        if let Some(sid) =
                                                            app.selected_session_id.clone()
                                                        {
                                                            let client = app.client.clone();
                                                            let id = aid_toggle.clone();
                                                            let next_enabled = *checked;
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
                                                    },
                                                )),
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

    /// Deep Review panel: Pierre-inspired virtualized `Diff` with Unified/Split modes,
    /// background Tree-Sitter syntax + word-level inline highlighting, hunk folding, text/line-range
    /// selection (`Ctrl+C`/`Ctrl+A`), and inline line-range review annotations.
    pub fn render_review_deep(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        div().size_full().flex().flex_col().overflow_hidden()
            .child(self.render_editor_tools(a, cx))
            .child(div().flex_1().min_h_0().overflow_hidden().child(self.render_review_content(a, cx)))
            .into_any_element()
    }

    fn render_review_content(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if let Some(source) = self.render_review_source(a, cx) {
            return source;
        }
        let p = a.palette();
        let s = a.spatial();

        // Sync DiffState only when the underlying session diffs actually change.
        let fp = fingerprint_diffs(&self.active_session.diffs);
        if fp != self.review_diff_fingerprint.get() {
            let (parsed_files, had_secret) = build_diff_files(&self.active_session.diffs);
            self.review_diff_fingerprint.set(fp);
            self.review_diff_had_secret.set(had_secret);
            self.review_diff_state.update(cx, |state, cx| {
                state.set_files(parsed_files, cx);
            });
        }
        let target_mode = if self.review_split_mode {
            DiffMode::Split
        } else {
            DiffMode::Unified
        };
        if self.review_diff_state.read(cx).mode() != target_mode {
            self.review_diff_state.update(cx, |state, cx| {
                state.set_mode(target_mode, cx);
            });
        }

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
                        "rev-toggle-tree",
                        RcIcon::FileTree,
                        if self.review_tree_open {
                            "Hide changed files sidebar"
                        } else {
                            "Show changed files sidebar"
                        },
                        self.review_tree_open,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_tree_open = !app.review_tree_open;
                            app.notify_workbench(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "rev-mode-unified",
                        RcIcon::DiffUnified,
                        "Unified diff",
                        !self.review_split_mode,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_split_mode = false;
                            app.review_diff_state
                                .update(cx, |s, cx| s.set_mode(DiffMode::Unified, cx));
                            app.notify_workbench(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "rev-mode-split",
                        RcIcon::DiffSplit,
                        "Split side-by-side diff",
                        self.review_split_mode,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_split_mode = true;
                            app.review_diff_state
                                .update(cx, |s, cx| s.set_mode(DiffMode::Split, cx));
                            app.notify_workbench(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "rev-soft-wrap",
                        RcIcon::WrapText,
                        if self.review_soft_wrap {
                            "Disable soft wrap"
                        } else {
                            "Enable soft wrap"
                        },
                        self.review_soft_wrap,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_soft_wrap = !app.review_soft_wrap;
                            app.notify_workbench(cx);
                        }),
                    ))
                    .child(icon_button(
                        a,
                        "rev-collapse-all",
                        RcIcon::ChevronsUpDown,
                        "Collapse or expand all files",
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            let all_collapsed = app.review_diff_state.read(cx).files().iter().all(
                                |f| app.review_diff_state.read(cx).is_file_collapsed(f.path()),
                            );
                            app.review_diff_state.update(cx, |s, cx| {
                                s.set_all_files_collapsed(!all_collapsed, cx);
                            });
                            app.notify_workbench(cx);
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
            .id("ext-review-deep-body")
            .flex_1()
            .min_h_0()
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(s.gap_sm())
            .overflow_hidden();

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

        let selected_idx = self
            .active_session
            .selected_diff_file
            .as_deref()
            .and_then(|sel| self.active_session.diffs.iter().position(|d| d.file == sel))
            .unwrap_or(0);
        let diff_item = &self.active_session.diffs[selected_idx];
        let source_file = diff_item.file.clone();
        let can_open = diff_item.status != "deleted" && crate::review_source::source_path(&source_file).is_some();
        let total_files = self.active_session.diffs.len();
        let total_additions: u32 = self.active_session.diffs.iter().map(|d| d.additions).sum();
        let total_deletions: u32 = self.active_session.diffs.iter().map(|d| d.deletions).sum();

        let file_weak = cx.entity().downgrade();
        let file_picker = ghost_chip_dropdown_with_suffix_lazy(
            a,
            "rev-file-picker",
            None,
            Some((RcIcon::FileCode, None)),
            directory_basename(&diff_item.file),
            Some(SharedString::from(format!(
                "+{total_additions} -{total_deletions} · {total_files} {}",
                if total_files == 1 { "file" } else { "files" }
            ))),
            true,
            true,
            "Jump to changed file",
            Anchor::TopLeft,
            move |_, cx| {
                let Some(entity) = file_weak.upgrade() else {
                    return Vec::new();
                };
                let weak = entity.downgrade();
                let app = entity.read(cx);
                let sel_idx = app
                    .active_session
                    .selected_diff_file
                    .as_deref()
                    .and_then(|sel| app.active_session.diffs.iter().position(|d| d.file == sel))
                    .unwrap_or(0);
                app.active_session
                    .diffs
                    .iter()
                    .enumerate()
                    .map(|(idx, d)| {
                        let w = weak.clone();
                        let f = d.file.clone();
                        let mark = if idx == sel_idx { "✓ " } else { "" };
                        let label = format!(
                            "{mark}{} (+{} -{})",
                            redact_text_preview(&d.file),
                            d.additions,
                            d.deletions
                        );
                        GhostMenuItem::new(label, move |_, cx| {
                            let _ = w.update(cx, |app, cx| {
                                let normalized = f.replace('\\', "/");
                                let scroll_path = normalized.trim_start_matches("./");
                                app.active_session.selected_diff_file = Some(f.clone());
                                app.review_diff_state.update(cx, |state, cx| {
                                    state.set_file_collapsed(scroll_path, false, cx);
                                    state.scroll_to_file(scroll_path, cx);
                                });
                                app.notify_workbench(cx);
                            });
                        })
                    })
                    .collect()
            },
        );

        let prev_file = (total_files > 1).then(|| {
            let idx = if selected_idx == 0 {
                total_files - 1
            } else {
                selected_idx - 1
            };
            self.active_session.diffs[idx].file.clone()
        });
        let next_file = (total_files > 1).then(|| {
            let idx = (selected_idx + 1) % total_files;
            self.active_session.diffs[idx].file.clone()
        });

        root = root.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .gap(s.gap_sm())
                .child(file_picker)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .when(can_open, |row| {
                            let label = if self.has_review_draft(&source_file, cx) {
                                "Resume draft"
                            } else {
                                "Open source"
                            };
                            row.child(Button::new(a, "review-open-source", label)
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.open_review_source(&source_file, window, cx);
                                })))
                        })
                        .when(self.review_diff_had_secret.get(), |row| {
                            row.child(
                                Badge::new(a, "rev-diff-redacted", "Secrets redacted")
                                    .tone(Tone::Warning),
                            )
                        })
                        .when(total_files > 1, |row| {
                            let prev = prev_file.clone();
                            let next = next_file.clone();
                            row.child(icon_button(
                                a,
                                "rev-file-prev",
                                RcIcon::ArrowLeft,
                                "Previous changed file",
                                false,
                                false,
                                cx.listener(move |app, _, _, cx| {
                                    if let Some(f) = prev.clone() {
                                        let normalized = f.replace('\\', "/");
                                        let scroll_path = normalized.trim_start_matches("./");
                                        app.active_session.selected_diff_file = Some(f);
                                        app.review_diff_state.update(cx, |state, cx| {
                                            state.set_file_collapsed(scroll_path, false, cx);
                                            state.scroll_to_file(scroll_path, cx);
                                        });
                                        app.notify_workbench(cx);
                                    }
                                }),
                            ))
                            .child(icon_button(
                                a,
                                "rev-file-next",
                                RcIcon::ArrowRight,
                                "Next changed file",
                                false,
                                false,
                                cx.listener(move |app, _, _, cx| {
                                    if let Some(f) = next.clone() {
                                        let normalized = f.replace('\\', "/");
                                        let scroll_path = normalized.trim_start_matches("./");
                                        app.active_session.selected_diff_file = Some(f);
                                        app.review_diff_state.update(cx, |state, cx| {
                                            state.set_file_collapsed(scroll_path, false, cx);
                                            state.scroll_to_file(scroll_path, cx);
                                        });
                                        app.notify_workbench(cx);
                                    }
                                }),
                            ))
                        }),
                ),
        );

        // Build inline Pierre-style review annotations anchored to their exact diff line/file.
        let mut comment_lookup: HashMap<SharedString, (String, Option<u32>, Option<u32>, String)> =
            HashMap::with_capacity(self.active_session.review_comments.len());
        let annotations: Vec<DiffAnnotation> = self
            .active_session
            .review_comments
            .iter()
            .map(|c| {
                let id = SharedString::from(c.id.clone());
                let normalized = c.file.replace('\\', "/");
                let path = SharedString::from(normalized.trim_start_matches("./").to_owned());
                comment_lookup.insert(id.clone(), (c.id.clone(), c.line, c.line_end, c.body.clone()));
                if let Some(ln) = c.line {
                    let anchor_line = c.line_end.unwrap_or(ln) as usize;
                    let side = if c.is_original {
                        DiffSide::Original
                    } else {
                        DiffSide::Modified
                    };
                    DiffAnnotation::line(
                        ElementId::Name(id),
                        DiffLinePosition::new(path, side, anchor_line),
                    )
                } else {
                    DiffAnnotation::file(ElementId::Name(id), path)
                }
            })
            .collect();

        let ann_a = a.clone();
        let ann_weak = cx.entity().downgrade();
        let add_weak = cx.entity().downgrade();
        let file_for_comment = self
            .review_pending_range
            .as_ref()
            .map(|r| r.path().to_string())
            .unwrap_or_else(|| diff_item.file.clone());

        let diff_surface = Diff::new(&self.review_diff_state)
            .size_full()
            .line_number(true)
            .syntax_highlight(true)
            .hover_highlight(DiffHoverHighlight::Both)
            .change_indicator(DiffChangeIndicator::Bars)
            .change_background(true)
            .soft_wrap(self.review_soft_wrap)
            .annotations(annotations)
            .render_annotation(move |ann, _, _| {
                let key: SharedString = match ann.id() {
                    ElementId::Name(name) => name.clone(),
                    other => SharedString::from(format!("{other:?}")),
                };
                let Some((cid, line, line_end, body)) = comment_lookup.get(&key).cloned() else {
                    return div().into_any_element();
                };
                let loc = match (line, line_end) {
                    (Some(s), Some(e)) => format!("L{s}–L{e}"),
                    (Some(s), None) => format!("L{s}"),
                    _ => "File".into(),
                };
                let rm_weak = ann_weak.clone();
                let rm_id = cid.clone();
                div()
                    .px(ann_a.spatial().inset_sm())
                    .py(px(4.))
                    .child(
                        Card::new(&ann_a).child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            Badge::new(
                                                &ann_a,
                                                SharedString::from(format!("rev-ann-b-{cid}")),
                                                loc,
                                            )
                                            .tone(Tone::Info),
                                        )
                                        .child(
                                            Text::new(&ann_a, body)
                                                .role(TextRole::Caption),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(2.))
                                        .child({
                                            let ed_weak = ann_weak.clone();
                                            let ed_id = cid.clone();
                                            icon_button(
                                                &ann_a,
                                                SharedString::from(format!("rev-ann-ed-{cid}")),
                                                RcIcon::Sliders,
                                                "Edit review comment",
                                                false,
                                                false,
                                                move |_, window, cx| {
                                                    let _ = ed_weak.update(cx, |app, cx| {
                                                        app.begin_edit_review_comment(
                                                            ed_id.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    });
                                                },
                                            )
                                        })
                                        .child(icon_button(
                                            &ann_a,
                                            SharedString::from(format!("rev-ann-rm-{cid}")),
                                            RcIcon::Trash,
                                            "Remove review comment",
                                            false,
                                            false,
                                            move |_, _, cx| {
                                                let _ = rm_weak.update(cx, |app, cx| {
                                                    app.remove_review_comment(&rm_id, cx);
                                                });
                                            },
                                        )),
                                ),
                        ),
                    )
                    .into_any_element()
            })
            .on_add_annotation(move |range, window, cx| {
                let range_owned = range.clone();
                let _ = add_weak.update(cx, |app, cx| {
                    app.active_session.selected_diff_file = Some(range_owned.path().to_string());
                    app.review_pending_range = Some(range_owned);
                    let focus = app.review_comment_input.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                    app.notify_workbench(cx);
                });
            });

        let diff_surface_box = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .rounded(a.radius())
            .border_1()
            .border_color(p.border.gpui())
            .bg(p.sunken.gpui())
            .overflow_hidden()
            .child(diff_surface);

        if self.review_tree_open {
            let filter_q = self
                .review_filter_input
                .read(cx)
                .value()
                .trim()
                .to_lowercase();
            let mut tree_list = div()
                .id("rev-file-tree-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(2.));
            for (idx, d) in self.active_session.diffs.iter().enumerate() {
                if !filter_q.is_empty() && !d.file.to_lowercase().contains(&filter_q) {
                    continue;
                }
                let f = d.file.clone();
                let is_sel = idx == selected_idx;
                tree_list = tree_list.child(
                    Button::new(
                        a,
                        SharedString::from(format!("rev-tree-f-{idx}")),
                        format!("{} (+{} -{})", directory_basename(&d.file), d.additions, d.deletions),
                    )
                    .variant(if is_sel {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Sm)
                    .block(true)
                    .on_click(cx.listener(move |app, _, _, cx| {
                        let normalized = f.replace('\\', "/");
                        let scroll_path = normalized.trim_start_matches("./");
                        app.active_session.selected_diff_file = Some(f.clone());
                        app.review_diff_state.update(cx, |state, cx| {
                            state.set_file_collapsed(scroll_path, false, cx);
                            state.scroll_to_file(scroll_path, cx);
                        });
                        app.notify_workbench(cx);
                    })),
                );
            }
            let tree_col = div()
                .w(px(200.))
                .flex_none()
                .h_full()
                .rounded(a.radius())
                .border_1()
                .border_color(p.border.gpui())
                .bg(p.canvas.gpui())
                .p(px(6.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(a.field(
                    "rev-file-filter",
                    &self.review_filter_input,
                    "Filter files",
                ))
                .child(tree_list);
            root = root.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .gap(s.gap_sm())
                    .child(tree_col)
                    .child(diff_surface_box),
            );
        } else {
            root = root.child(diff_surface_box);
        }

        // Active line-range target badge when user clicked `+` on a line or selection
        if let Some(ref range) = self.review_pending_range {
            let start = range.start().min(range.end());
            let end = range.start().max(range.end());
            let target_label = if start == end {
                format!("{}:L{start}", directory_basename(range.path()))
            } else {
                format!("{}:L{start}–L{end}", directory_basename(range.path()))
            };
            root = root.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                Badge::new(a, "rev-pending-target", target_label)
                                    .tone(Tone::Info),
                            )
                            .child(
                                Text::new(a, "Commenting on selected diff lines")
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    )
                    .child(icon_button(
                        a,
                        "rev-pending-clear",
                        RcIcon::Close,
                        "Clear selected line range",
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_pending_range = None;
                            app.notify_workbench(cx);
                        }),
                    )),
            );
        }

        // Inline review comment bar attaching straight to ComposerCommentChips & DiffAnnotations
        root = root.child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(s.gap_sm())
                .child(div().flex_1().min_w_0().child(a.field(
                    "rev-inline-comment",
                    &self.review_comment_input,
                    if self.review_pending_range.is_some() {
                        "Comment on selected lines (Enter to attach)…"
                    } else {
                        "Hover any diff line & click + to annotate, or comment on file…"
                    },
                )))
                .child(
                    Button::new(
                        a,
                        "btn-rev-add-comment",
                        if self.editing_review_comment_id.is_some() {
                            "Update"
                        } else {
                            "Attach"
                        },
                    )
                    .variant(ButtonVariant::Primary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.add_review_comment(file_for_comment.clone(), window, cx);
                    })),
                )
                .when(self.editing_review_comment_id.is_some(), |row| {
                    row.child(
                        Button::new(a, "btn-rev-cancel-edit", "Cancel")
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.editing_review_comment_id = None;
                                app.review_comment_input
                                    .update(cx, |st, cx| st.set_value("", window, cx));
                                app.notify_workbench(cx);
                            })),
                    )
                }),
        );

        if !self.active_session.review_comments.is_empty() {
            root = root.child(
                div().flex_none().flex().justify_end().child(
                    Button::new(
                        a,
                        "btn-rev-send-comments",
                        format!(
                            "Send {} review comment(s) to Composer",
                            self.active_session.review_comments.len()
                        ),
                    )
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.send_review_comments_to_composer(window, cx);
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

    /// Renders an interactive, virtualized 2D VT100/xterm terminal emulator powered by `vte`,
    /// with 2,000-line scrollback, alternate screen (`vim`/`htop`), 16/256/TrueColor semantic
    /// styling, `Ctrl+Shift+C`/`Ctrl+Shift+V` copy/paste, automatic secret redaction, and live PTY
    /// keyboard forwarding.
    pub fn render_vt100_terminal_block(
        &self,
        a: &Appearance,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        const QUICK_KEYS: [(&str, &str, &str); 6] = [
            ("vt100-btn-ctrlc", "Ctrl+C", "\x03"),
            ("vt100-btn-ctrld", "Ctrl+D", "\x04"),
            ("vt100-btn-ctrll", "Ctrl+L", "\x0c"),
            ("vt100-btn-tab", "Tab", "\t"),
            ("vt100-btn-up", "↑", "\x1b[A"),
            ("vt100-btn-down", "↓", "\x1b[B"),
        ];

        let p = a.palette();
        let s = a.spatial();
        let safe_output = redact_text_preview(raw);
        let screen = parse_vt100_screen_cached(
            &safe_output,
            usize::from(self.pty_cols).max(DEFAULT_TERM_COLS),
            usize::from(self.pty_rows).max(DEFAULT_TERM_ROWS),
            DEFAULT_SCROLLBACK_LIMIT,
        );

        let active_pty = self
            .active_session
            .active_pty_id
            .as_deref()
            .and_then(|id| self.active_session.ptys.iter().find(|pty| pty.info.id == id))
            .or_else(|| self.active_session.ptys.first());
        let has_active_pty = active_pty.is_some();
        let pty_connected = active_pty.is_some_and(|pty| pty.connected);

        let copy_plain = screen.plain_text.clone();
        let key_copy_plain = screen.plain_text.clone();

        let mut controls = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .child(
                Button::new(a, "vt100-btn-focus", "Focus PTY")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.terminal_focus.focus(window, cx);
                        app.notify_workbench(cx);
                    })),
            );

        for (id, label, seq) in QUICK_KEYS {
            controls = controls.child(
                Button::new(a, id, label)
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, window, cx| {
                        app.send_pty_raw_bytes(seq.to_owned(), window, cx);
                    })),
            );
        }

        controls = controls
            .child(
                Button::new(a, "vt100-sz-80", "80×24")
                    .variant(if self.pty_cols == 80 {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.resize_active_pty(80, 24, window, cx);
                    })),
            )
            .child(
                Button::new(a, "vt100-sz-120", "120×32")
                    .variant(if self.pty_cols == 120 {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.resize_active_pty(120, 32, window, cx);
                    })),
            )
            .child(
                Button::new(a, "vt100-sz-160", "160×44")
                    .variant(if self.pty_cols == 160 {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.resize_active_pty(160, 44, window, cx);
                    })),
            )
            .child(icon_button(
                a,
                "vt100-btn-copy",
                RcIcon::Copy,
                "Copy terminal output (Ctrl+Shift+C)",
                false,
                false,
                cx.listener(move |app, _, _, cx| {
                    app.copy_text(copy_plain.clone(), "Terminal output", cx);
                }),
            ))
            .child(
                Button::new(a, "vt100-btn-paste", "Paste")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        if let Some(clip) = cx.read_from_clipboard()
                            && let Some(text) = clip.text()
                            && !text.is_empty()
                        {
                            app.send_pty_raw_bytes(text, window, cx);
                        }
                    })),
            );

        let toolbar = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(s.gap_sm())
            .child(controls)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when_some(screen.title.clone(), |row, title| {
                        row.child(
                            Badge::new(a, "vt100-osc-title", truncate_chars(&title, 28))
                                .tone(Tone::Neutral),
                        )
                    })
                    .when(screen.alt_screen, |row| {
                        row.child(Badge::new(a, "vt100-alt-badge", "TUI").tone(Tone::Info))
                    })
                    .when(has_active_pty, |row| {
                        row.child(
                            Text::new(
                                a,
                                format!("Ln {}, Col {}", screen.cursor_line + 1, screen.cursor_col + 1),
                            )
                            .role(TextRole::Caption)
                            .muted(true),
                        )
                        .child(
                            Badge::new(a, "vt100-live-pty-badge", "Live PTY").tone(
                                if pty_connected {
                                    Tone::Success
                                } else {
                                    Tone::Neutral
                                },
                            ),
                        )
                    }),
            );

        let focus_color = p.primary.gpui();
        let click_focus = self.terminal_focus.clone();
        let query = self.terminal_search_input.read(cx).value();
        let matches = crate::vt100::matching_rows(&screen.plain_text, &query);
        let line_count = matches.as_ref().map_or(screen.lines.len(), Vec::len);
        let search = div().flex().items_center().gap(s.gap_sm())
            .child(div().flex_1().child(a.field("terminal-find", &self.terminal_search_input, "Find in terminal output")))
            .child(Text::new(a, format!("{line_count} lines")).role(TextRole::Caption));
        let is_empty_screen = line_count == 0
            || (matches.is_none() && line_count == 1 && screen.lines[0].spans.is_empty());

        let mut container = div()
            .id("vt100-screen-scroll")
            .track_focus(&self.terminal_focus)
            .tab_stop(true)
            .w_full()
            .h(px(360.))
            .rounded(a.radius())
            .bg(p.sunken.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .focus_visible(move |style| style.border_color(focus_color))
            .p(px(8.))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                click_focus.focus(window, cx);
            })
            .on_key_down(cx.listener(move |app, event: &KeyDownEvent, window, cx| {
                let mods = KeyModifiers {
                    control: event.keystroke.modifiers.control,
                    alt: event.keystroke.modifiers.alt,
                    shift: event.keystroke.modifiers.shift,
                    platform: event.keystroke.modifiers.platform,
                };
                // Ctrl+Shift+C copies visible terminal buffer; Ctrl+Shift+V pastes clipboard to PTY
                if mods.control && mods.shift && !mods.alt {
                    let k = event.keystroke.key.to_ascii_lowercase();
                    if k == "c" {
                        app.copy_text(key_copy_plain.clone(), "Terminal output", cx);
                        cx.stop_propagation();
                        return;
                    }
                    if k == "v" {
                        if let Some(clip) = cx.read_from_clipboard()
                            && let Some(text) = clip.text()
                            && !text.is_empty()
                        {
                            app.send_pty_raw_bytes(text, window, cx);
                        }
                        cx.stop_propagation();
                        return;
                    }
                }
                if let Some(seq) = encode_key_to_pty(
                    event.keystroke.key.as_str(),
                    event.keystroke.key_char.as_deref(),
                    mods,
                ) {
                    app.send_pty_raw_bytes(seq, window, cx);
                    cx.stop_propagation();
                }
            }));

        if is_empty_screen {
            container = container.child(
                Text::new(
                    a,
                    if matches.is_some() { "No matching lines" } else { "Terminal ready — click Focus PTY to type directly, or launch a PTY session." },
                )
                .role(TextRole::Code)
                .muted(true),
            );
        } else {
            let term_a = a.clone();
            let term_screen = std::sync::Arc::clone(&screen);
            let term_ulist = uniform_list("vt100-grid-ulist", line_count, move |range, _, _| {
                let p = term_a.palette();
                let font_size = term_a.text_size(TextRole::Code);
                let mono = term_a.mono_family();
                let tone_color = |tone: AnsiTone| match tone {
                    AnsiTone::Normal | AnsiTone::Bold => p.ink.gpui(),
                    AnsiTone::Muted => p.muted.gpui(),
                    AnsiTone::Success => p.success.gpui(),
                    AnsiTone::Warning => term_a.series_color(SeriesRole::Five).gpui(),
                    AnsiTone::Danger => p.danger.gpui(),
                    AnsiTone::Info => term_a.series_color(SeriesRole::Two).gpui(),
                    AnsiTone::Accent => p.primary.gpui(),
                };
                let mut rows = Vec::with_capacity(range.len());
                for idx in range {
                    let idx = matches.as_ref().map_or(idx, |rows| rows[idx]);
                    let Some(line) = term_screen.lines.get(idx) else {
                        continue;
                    };
                    let is_cursor_line =
                        term_screen.cursor_visible && idx == term_screen.cursor_line;
                    let mut row = div()
                        .w_full()
                        .h(px(18.))
                        .overflow_hidden()
                        .flex()
                        .items_center();
                    for span in &line.spans {
                        let base_fg = tone_color(span.tone);
                        let base_bg = span.bg.map(|t| tone_color(t).opacity(0.22));
                        let (fg, bg) = if span.inverse {
                            (p.sunken.gpui(), Some(base_fg))
                        } else {
                            (base_fg, base_bg)
                        };
                        let mut cell = div()
                            .font_family(mono.clone())
                            .text_size(font_size)
                            .font_weight(if span.bold || span.tone == AnsiTone::Bold {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(fg)
                            .whitespace_nowrap();
                        if let Some(bg_color) = bg {
                            cell = cell.bg(bg_color);
                        }
                        if span.italic {
                            cell = cell.italic();
                        }
                        if span.underline {
                            cell = cell.underline();
                        }
                        row = row.child(cell.child(span.text.clone()));
                    }
                    if is_cursor_line {
                        row = row.child(
                            div()
                                .w(px(7.))
                                .h(px(14.))
                                .ml(px(1.))
                                .bg(p.primary.gpui().opacity(0.65)),
                        );
                    }
                    rows.push(row.into_any_element());
                }
                rows
            })
            .track_scroll(&self.terminal_scroll_handle)
            .size_full();

            container = container.child(term_ulist);
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(toolbar)
            .child(search)
            .child(container)
            .into_any_element()
    }

    /// Compact borderless icon-only Open-in-App SplitButton matching `gui-extensions/src/file/open-in-app.tsx`.
    pub fn render_open_in_app_menu(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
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

    /// Renders Rich Artifact Preview for Images / Markdown / CSV / JSON / Code in the File viewer with automatic secret redaction.
    pub fn render_rich_file_preview(
        &self,
        a: &Appearance,
        path: &str,
        content: &str,
        workspace_dir: &str,
    ) -> AnyElement {
        let lower = path.to_lowercase();
        let is_raster_img = lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".gif")
            || lower.ends_with(".webp")
            || lower.ends_with(".bmp");
        if is_raster_img && !self.file_preview_source_mode {
            let full_path = if std::path::Path::new(path).is_absolute() {
                std::path::PathBuf::from(path)
            } else {
                std::path::PathBuf::from(workspace_dir).join(path)
            };
            return Card::new(a)
                .child(
                    img(full_path)
                        .max_w_full()
                        .max_h(px(360.))
                        .rounded(a.radius())
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element();
        }
        let kind = artifact_kind(path);
        if !self.file_preview_source_mode && kind == ArtifactKind::Markdown {
            let safe = redact_text_preview(content);
            return Card::new(a)
                .child(render_markdown_body(a, "file-md-preview", &safe))
                .into_any_element();
        }
        if !self.file_preview_source_mode && kind == ArtifactKind::Table {
            let safe = redact_text_preview(content);
            let sep = if lower.ends_with(".tsv") { '\t' } else { ',' };
            let mut table = div().flex().flex_col().gap(px(4.));
            for (r_idx, line) in safe.lines().take(50).enumerate() {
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
        {
            let (pretty, _) = redact_json_preview(&val, 24_000);
            return CodeBlock::new(a, "file-json-preview", pretty).into_any_element();
        }
        let safe = redact_text_preview(content);
        CodeBlock::new(
            a,
            "file-code-preview",
            safe.chars().take(24_000).collect::<String>(),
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
                            app.status_banner = Some(format!(
                                "Requested move to {}.",
                                redact_text_preview(&target)
                            ));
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
                    .property("Title", redact_text_preview(&session_display_title(ses)))
                    .property("Session ID", ses.id.clone())
                    .property("Directory", redact_text_preview(&ses.location.directory))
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
                    )
                    .child(icon_button(
                        a,
                        "btn-det-copy-sid",
                        RcIcon::Copy,
                        "Copy session ID",
                        false,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.copy_active_session_id(cx);
                        }),
                    )),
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
                                .child(
                                    Text::new(a, redact_text_preview(&srv.name))
                                        .role(TextRole::Caption),
                                ),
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

        if !self.server_plugins.is_empty() {
            root = root.child(Eyebrow::new(
                a,
                format!("Workspace Plugins ({})", self.server_plugins.len()),
            ));
            for (idx, plug) in self.server_plugins.iter().take(12).enumerate() {
                let pid = plug.id.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(
                                    a,
                                    redact_text_preview(plug.name.as_deref().unwrap_or(&plug.id)),
                                )
                                .role(TextRole::Caption)
                                .medium(true),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("det-plug-v-{idx}")),
                                            plug.version.clone().unwrap_or_else(|| "active".into()),
                                        )
                                        .tone(Tone::Success),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("det-plug-upd-{idx}")),
                                            "Update",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.update_plugin_action(pid.clone(), window, cx);
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }

        if !self.skills.is_empty() {
            root = root.child(Eyebrow::new(a, format!("Skills ({})", self.skills.len())));
            for (idx, sk) in self.skills.iter().take(12).enumerate() {
                let sname = sk.name.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, redact_text_preview(&sk.name))
                                    .role(TextRole::Caption),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("det-sk-load-{idx}")),
                                    "Load",
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, _, cx| {
                                    if let Some(sid) = app.selected_session_id.clone() {
                                        let client = app.client.clone();
                                        let n = sname.clone();
                                        app.runtime.spawn(async move {
                                            let _ = client.session_load_skill(&sid, &n).await;
                                        });
                                        app.status_banner = Some(format!("Loaded skill `{sname}`."));
                                        cx.notify();
                                    }
                                })),
                            ),
                    ),
                );
            }
        }

        if let Some(ref lsp) = self.lsp_status {
            let (pretty, _) = redact_json_preview(lsp, 1200);
            root = root
                .child(Eyebrow::new(a, "LSP Language Servers"))
                .child(CodeBlock::new(a, "det-lsp-status", pretty));
        }

        root.into_any_element()
    }

    /// `window.bottom` Debug Performance & Live SSE Metrics Strip (matching `gui-extensions/src/debug/bar.tsx`).
    pub fn render_debug_bottom_bar(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if !self.debug_bar_open {
            return div().into_any_element();
        }
        let p = a.palette();
        let last_event_preview = self.sse_debug_log.back().map(|entry| {
            truncate_chars(
                &redact_text_preview(&format!("{}: {}", entry.event_type, entry.preview)),
                48,
            )
        });

        let perf_summary = self
            .server_performance
            .as_ref()
            .map(|v| v.get("data").unwrap_or(v))
            .and_then(|perf| {
                let p50 = perf.get("latencyP50").and_then(Value::as_f64);
                let tps = perf.get("throughputP50").and_then(Value::as_f64);
                if p50.is_none() && tps.is_none() {
                    return None;
                }
                let lat = p50
                    .map(|v| format!("P50 {}ms", v.round() as i64))
                    .unwrap_or_default();
                let rate = tps
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .map(|v| format!("{:.0} tok/s", v.min(5_000.0)))
                    .unwrap_or_default();
                Some(format!("{lat} {rate}").trim().to_owned())
            });
        let rss_mib = (self.desktop_rss_bytes as f64) / (1024.0 * 1024.0);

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
                            if self.sse_connected {
                                "SSE Live"
                            } else {
                                "SSE Offline"
                            },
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
                    .when(rss_mib > 0.1, |row| {
                        row.child(
                            Text::new(a, format!("RAM: {rss_mib:.1} MiB"))
                                .role(TextRole::Code)
                                .muted(true),
                        )
                    })
                    .when_some(perf_summary, |row, perf_txt| {
                        row.child(Text::new(a, perf_txt).role(TextRole::Code).muted(true))
                    })
                    .child(
                        Text::new(
                            a,
                            format!(
                                "Sessions: {} · Models: {}",
                                self.sessions.len(),
                                self.models.len()
                            ),
                        )
                        .role(TextRole::Code)
                        .muted(true),
                    )
                    .when_some(last_event_preview, |row, preview| {
                        row.child(Text::new(a, preview).role(TextRole::Code).muted(true))
                    }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[::core::prelude::v1::test]
    fn redacts_secrets_in_text_and_json_previews() {
        let raw = "Authorization: Bearer super_secret_token_1234567890";
        let safe = redact_text_preview(raw);
        assert!(!safe.contains("super_secret_token_1234567890"));
        assert!(safe.contains("[redacted:"));

        let payload = json!({
            "webhook": "https://hooks.example.com/notify?token=abc123secret",
            "apiKey": "sk-ant-1234567890abcdefghijklmno",
            "status": "ok"
        });
        let (pretty, had_secret) = redact_json_preview(&payload, 4096);
        assert!(had_secret);
        assert!(!pretty.contains("abc123secret"));
        assert!(!pretty.contains("sk-ant-1234567890abcdefghijklmno"));
        assert!(pretty.contains("\"status\": \"ok\""));
    }

    #[::core::prelude::v1::test]
    fn formats_monitor_labels_without_ansi_or_url_secrets() {
        let label = format_monitor_display_label(
            "mon_health",
            Some("fallback"),
            Some("\x1b[32mcurl https://user:pass@api.example.com/v1/health?token=secret"),
        );
        assert_eq!(label, "curl https://api.example.com/v1/health (mon_health)");
        assert!(!label.contains("pass"));
        assert!(!label.contains("secret"));
    }

    #[::core::prelude::v1::test]
    fn classifies_pairing_routes_excluding_loopback() {
        let urls = vec![
            "http://127.0.0.1:35555".to_owned(),
            "http://192.168.1.40:35555".to_owned(),
            "http://100.80.12.9:35555".to_owned(),
        ];
        let routes = classify_reachable_routes(&urls, "https://redcode.example.com");
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].kind, RouteKind::Custom);
        assert_eq!(routes[1].kind, RouteKind::Local);
        assert_eq!(routes[2].kind, RouteKind::Vpn);
    }

    #[::core::prelude::v1::test]
    fn fingerprints_diffs_deterministically() {
        let a = vec![redcode_client::FileDiffInfo {
            file: "src/lib.rs".into(),
            patch: "@@ -1,1 +1,1 @@\n-fn a() {}\n+fn b() {}\n".into(),
            additions: 1,
            deletions: 1,
            status: "modified".into(),
        }];
        let mut b = a.clone();
        assert_eq!(fingerprint_diffs(&a), fingerprint_diffs(&b));
        b[0].patch.push_str("+fn c() {}\n");
        assert_ne!(fingerprint_diffs(&a), fingerprint_diffs(&b));
    }
}
