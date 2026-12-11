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
    GhostMenuItem, RcIcon, ghost_chip_dropdown, ghost_chip_dropdown_with_suffix_lazy,
    ghost_icon_dropdown, icon_button,
};
use crate::markdown::render_markdown_body;
use crate::state::{
    ConnectionState, InspectorTab, directory_basename, session_display_title, truncate_chars,
};
use crate::vt100::{AnsiTone, KeyModifiers, encode_key_to_pty, parse_vt100_lines};
use redcode_app::gui_extensions::pairing::routes::{PairingRoute, RouteKind, pairing_routes};
use redcode_app::util::artifact::{ArtifactKind, artifact_kind};
use redcode_app::util::monitor_label::{MonitorDescriptor, monitor_label};
use redcode_app::util::redact::{contains_secret, redact, redact_deep, redact_url};
use reddb_design_system_gpui::{
    Appearance, ControlSize, SeriesRole, TextRole,
    app::{DiffLine, PropertyPanel},
    base::{
        Badge, Button, ButtonVariant, Card, CodeBlock, EmptyState, Eyebrow, StatusIndicator,
        Switch, Text, Tone,
    },
    gpui::{prelude::FluentBuilder as _, *},
};
use serde_json::Value;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, RwLock};

struct CachedReviewDiff {
    had_secret: bool,
    truncated: bool,
    unified: Vec<DiffLine>,
    split_left: Vec<DiffLine>,
    split_right: Vec<DiffLine>,
}

type ReviewDiffCacheMap = HashMap<(u64, usize), Arc<CachedReviewDiff>>;

static REVIEW_DIFF_CACHE: LazyLock<RwLock<ReviewDiffCacheMap>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn cached_review_diff(file: &str, patch: &str) -> Arc<CachedReviewDiff> {
    let mut h = DefaultHasher::new();
    file.hash(&mut h);
    patch.hash(&mut h);
    let key = (h.finish(), patch.len());
    if let Ok(map) = REVIEW_DIFF_CACHE.read()
        && let Some(entry) = map.get(&key)
    {
        return Arc::clone(entry);
    }
    let had_secret = contains_secret(patch);
    let safe_patch = redact_text_preview(patch);
    let (unified, truncated) = parse_unified_patch(&safe_patch, 2000);
    let (split_left, split_right) = split_diff_columns(&unified);
    let entry = Arc::new(CachedReviewDiff {
        had_secret,
        truncated,
        unified,
        split_left,
        split_right,
    });
    if let Ok(mut map) = REVIEW_DIFF_CACHE.write() {
        if map.len() >= 128 {
            map.clear();
        }
        map.insert(key, Arc::clone(&entry));
    }
    entry
}

fn render_diff_line_cell(a: &Appearance, line: &DiffLine) -> AnyElement {
    let p = a.palette();
    let s = a.spatial();
    let (prefix, text, bg, fg) = match line {
        DiffLine::Context(t) => (" ", t.clone(), p.sunken.gpui(), p.ink.gpui()),
        DiffLine::Added(t) => (
            "+",
            t.clone(),
            p.success.gpui().opacity(0.14),
            p.success.gpui(),
        ),
        DiffLine::Removed(t) => (
            "-",
            t.clone(),
            p.danger.gpui().opacity(0.14),
            p.danger.gpui(),
        ),
    };
    div()
        .w_full()
        .h(px(20.))
        .px(s.inset_sm())
        .bg(bg)
        .overflow_hidden()
        .flex()
        .items_center()
        .child(
            a.text(TextRole::Code)
                .font_family(a.mono_family())
                .text_color(fg)
                .whitespace_nowrap()
                .child(format!("{prefix} {text}")),
        )
        .into_any_element()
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
            Self::Git => "git",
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

/// Splits unified diff lines into aligned left ("Before") and right ("After") columns for side-by-side DS `Diff`.
fn split_diff_columns(lines: &[DiffLine]) -> (Vec<DiffLine>, Vec<DiffLine>) {
    let mut left = Vec::with_capacity(lines.len());
    let mut right = Vec::with_capacity(lines.len());
    for line in lines {
        match line {
            DiffLine::Removed(text) => {
                left.push(DiffLine::Removed(text.clone()));
                right.push(DiffLine::Context("".into()));
            }
            DiffLine::Added(text) => {
                left.push(DiffLine::Context("".into()));
                right.push(DiffLine::Added(text.clone()));
            }
            DiffLine::Context(text) => {
                left.push(DiffLine::Context(text.clone()));
                right.push(DiffLine::Context(text.clone()));
            }
        }
    }
    (left, right)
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
                                            Badge::new(
                                                a,
                                                SharedString::from(format!("deliv-art-kind-{idx}")),
                                                kind_label,
                                            )
                                            .tone(Tone::Info),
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
                        "rev-mode-unified",
                        RcIcon::DiffUnified,
                        "Unified diff",
                        !self.review_split_mode,
                        false,
                        cx.listener(|app, _, _, cx| {
                            app.review_split_mode = false;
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
            .p(s.inset_md())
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
        let total_files = self.active_session.diffs.len();

        let file_weak = cx.entity().downgrade();
        let file_picker = ghost_chip_dropdown_with_suffix_lazy(
            a,
            "rev-file-picker",
            None,
            Some((RcIcon::FileCode, None)),
            directory_basename(&diff_item.file),
            Some(SharedString::from(format!(
                "+{} -{} · {} {}",
                diff_item.additions,
                diff_item.deletions,
                total_files,
                if total_files == 1 { "file" } else { "files" }
            ))),
            true,
            true,
            "Select changed file",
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
                                app.active_session.selected_diff_file = Some(f.clone());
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
                .when(total_files > 1, |row| {
                    let prev = prev_file.clone();
                    let next = next_file.clone();
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .child(icon_button(
                                a,
                                "rev-file-prev",
                                RcIcon::ArrowLeft,
                                "Previous changed file",
                                false,
                                false,
                                cx.listener(move |app, _, _, cx| {
                                    if let Some(f) = prev.clone() {
                                        app.active_session.selected_diff_file = Some(f);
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
                                        app.active_session.selected_diff_file = Some(f);
                                        app.notify_workbench(cx);
                                    }
                                }),
                            )),
                    )
                }),
        );

        {
            let file_for_comment = diff_item.file.clone();
            let cached = cached_review_diff(&diff_item.file, &diff_item.patch);

            root = root.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(s.gap_sm())
                    .child(Text::new(a, redact_text_preview(&diff_item.file)).role(TextRole::Code))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(
                                Badge::new(
                                    a,
                                    "rev-diff-stats",
                                    format!("+{} -{}", diff_item.additions, diff_item.deletions),
                                )
                                .tone(Tone::Info),
                            )
                            .when(cached.had_secret, |row| {
                                row.child(
                                    Badge::new(a, "rev-diff-redacted", "Secrets redacted")
                                        .tone(Tone::Warning),
                                )
                            })
                            .when(cached.truncated, |row| {
                                row.child(
                                    Badge::new(a, "rev-diff-truncated", "Truncated")
                                        .tone(Tone::Neutral),
                                )
                            }),
                    ),
            );

            let split_mode = self.review_split_mode;
            let row_count = if split_mode {
                cached.split_left.len().max(cached.split_right.len())
            } else {
                cached.unified.len()
            };
            let diff_a = a.clone();
            let diff_data = Arc::clone(&cached);
            let diff_ulist = uniform_list("review-diff-ulist", row_count, move |range, _, _| {
                let mut rows = Vec::with_capacity(range.len());
                let p = diff_a.palette();
                for idx in range {
                    if split_mode {
                        let left_el = diff_data
                            .split_left
                            .get(idx)
                            .map(|l| render_diff_line_cell(&diff_a, l))
                            .unwrap_or_else(|| div().w_full().h(px(20.)).into_any_element());
                        let right_el = diff_data
                            .split_right
                            .get(idx)
                            .map(|l| render_diff_line_cell(&diff_a, l))
                            .unwrap_or_else(|| div().w_full().h(px(20.)).into_any_element());
                        rows.push(
                            div()
                                .w_full()
                                .h(px(20.))
                                .flex()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .border_r_1()
                                        .border_color(p.border.gpui())
                                        .child(left_el),
                                )
                                .child(div().flex_1().min_w_0().child(right_el))
                                .into_any_element(),
                        );
                    } else if let Some(line) = diff_data.unified.get(idx) {
                        rows.push(render_diff_line_cell(&diff_a, line));
                    }
                }
                rows
            })
            .track_scroll(&self.review_diff_scroll_handle)
            .size_full();

            root = root.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .rounded(a.radius())
                    .border_1()
                    .border_color(p.border.gpui())
                    .bg(p.sunken.gpui())
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .when(split_mode, |box_div| {
                        box_div.child(
                            div()
                                .flex_none()
                                .h(px(24.))
                                .px(s.inset_sm())
                                .border_b_1()
                                .border_color(p.border.gpui())
                                .bg(p.raised.gpui())
                                .flex()
                                .items_center()
                                .child(div().flex_1().child(Eyebrow::new(a, "Before")))
                                .child(div().flex_1().child(Eyebrow::new(a, "After"))),
                        )
                    })
                    .child(div().flex_1().min_h_0().w_full().overflow_hidden().child(diff_ulist)),
            );

            // Inline review comment bar attaching straight to ComposerCommentChips
            root = root.child(
                div()
                    .flex_none()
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
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(mode_bar)
            .child(root)
            .into_any_element()
    }

    /// Renders an interactive, focusable VT100/ANSI color-aware terminal surface using 100% DS
    /// tokens, automatic secret redaction, a quick-key DS toolbar, and direct PTY keyboard forwarding.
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
        let parsed = parse_vt100_lines(&safe_output, 250);

        let active_pty = self
            .active_session
            .active_pty_id
            .as_deref()
            .and_then(|id| self.active_session.ptys.iter().find(|pty| pty.info.id == id))
            .or_else(|| self.active_session.ptys.first());
        let has_active_pty = active_pty.is_some();
        let pty_connected = active_pty.is_some_and(|pty| pty.connected);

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
                        cx.notify();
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

        let toolbar = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(s.gap_sm())
            .child(controls)
            .when(has_active_pty, |row| {
                row.child(
                    Badge::new(a, "vt100-live-pty-badge", "Live PTY").tone(if pty_connected {
                        Tone::Success
                    } else {
                        Tone::Neutral
                    }),
                )
            });

        let focus_color = p.primary.gpui();
        let click_focus = self.terminal_focus.clone();
        let mut col = div()
            .id("vt100-screen-scroll")
            .track_focus(&self.terminal_focus)
            .tab_stop(true)
            .w_full()
            .max_h(px(360.))
            .overflow_y_scroll()
            .rounded(a.radius())
            .bg(p.sunken.gpui())
            .border_1()
            .border_color(p.border.gpui())
            .focus_visible(move |style| style.border_color(focus_color))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                click_focus.focus(window, cx);
            })
            .on_key_down(cx.listener(|app, event: &KeyDownEvent, window, cx| {
                let mods = KeyModifiers {
                    control: event.keystroke.modifiers.control,
                    alt: event.keystroke.modifiers.alt,
                    shift: event.keystroke.modifiers.shift,
                    platform: event.keystroke.modifiers.platform,
                };
                if let Some(seq) = encode_key_to_pty(
                    event.keystroke.key.as_str(),
                    event.keystroke.key_char.as_deref(),
                    mods,
                ) {
                    app.send_pty_raw_bytes(seq, window, cx);
                    cx.stop_propagation();
                }
            }));

        if parsed.is_empty() || (parsed.len() == 1 && parsed[0].spans.is_empty()) {
            col = col.child(
                Text::new(
                    a,
                    "Terminal ready — click Focus PTY to type directly, or launch a PTY session.",
                )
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

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(toolbar)
            .child(col)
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

    /// Renders Rich Artifact Preview for Markdown / CSV / JSON / Code in the File viewer with automatic secret redaction.
    pub fn render_rich_file_preview(
        &self,
        a: &Appearance,
        path: &str,
        content: &str,
    ) -> AnyElement {
        let lower = path.to_lowercase();
        let kind = artifact_kind(path);
        if kind == ArtifactKind::Markdown {
            let safe = redact_text_preview(content);
            return Card::new(a)
                .child(render_markdown_body(a, "file-md-preview", &safe))
                .into_any_element();
        }
        if kind == ArtifactKind::Table {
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

        root.into_any_element()
    }

    /// `window.bottom` Debug Performance & Live SSE Metrics Strip (matching `gui-extensions/src/debug/bar.tsx`).
    pub fn render_debug_bottom_bar(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        if !self.debug_bar_open {
            return div().into_any_element();
        }
        let p = a.palette();
        let last_event_preview = self.sse_debug_log.last().map(|entry| {
            truncate_chars(
                &redact_text_preview(&format!("{}: {}", entry.event_type, entry.preview)),
                48,
            )
        });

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
    fn splits_unified_diff_lines_into_aligned_columns() {
        let lines = vec![
            DiffLine::Context("fn a() {}".into()),
            DiffLine::Removed("fn old() {}".into()),
            DiffLine::Added("fn new() {}".into()),
        ];
        let (left, right) = split_diff_columns(&lines);
        assert_eq!(left.len(), 3);
        assert_eq!(right.len(), 3);
        assert!(matches!(left[1], DiffLine::Removed(_)));
        assert!(matches!(right[2], DiffLine::Added(_)));
    }
}
