//! Wave 3 — Full 4-Section Home Dashboard (`Page::Home`, matching `packages/app/src/home/`):
//! 1. Projects Scope Dropdown & Quick Actions
//! 2. Activity Dashboard (Period filter, Running / Needs me drilldowns, KPIs, Top Models)
//! 3. Runtime & Performance Telemetry (8 KPI cards + jump to Agents -> Memory)
//! 4. Day-grouped Sessions List (Today, Yesterday, This week, Older) with quick actions.

use crate::app::RedcodeDesktop;
use crate::engine::{format_elapsed_ms, normalize_workspace_key, project_display_name};
use crate::icons::{GhostMenuItem, RcIcon, ghost_chip_dropdown, icon_button};
use crate::state::{
    AgentsView, ConnectionState, Page, format_relative_age, monogram, online_worker_count,
    session_display_title, truncate_chars,
};
use redcode_client::SessionInfo;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::PageHeading,
    base::{
        Badge, Button, ButtonVariant, Card, CardPadding, EmptyState, EmptyStateSize, Eyebrow,
        StatusIndicator, Text, Tone,
    },
    data::{KpiCard, MetricStrip},
    gpui::{
        component::{
            Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn session_day_bucket(epoch_ms: Option<u64>, now_ms: u64) -> &'static str {
    let Some(ms) = epoch_ms else {
        return "Older";
    };
    let age_secs = now_ms.saturating_sub(ms) / 1000;
    if age_secs < 86_400 {
        "Today"
    } else if age_secs < 86_400 * 2 {
        "Yesterday"
    } else if age_secs < 86_400 * 7 {
        "This week"
    } else {
        "Older"
    }
}

impl RedcodeDesktop {
    pub fn render_home_dashboard(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let weak = cx.entity().downgrade();
        let now_ms = now_epoch_ms();

        // Map normalized workspace keys -> explicit project names from `self.projects`
        let mut project_names: BTreeMap<String, String> = BTreeMap::new();
        for pr in &self.projects {
            if let Some(dir) = pr.directory.as_deref().or(pr.worktree.as_deref())
                && let Some(name) = pr.name.as_deref()
                && !name.is_empty()
            {
                project_names.insert(normalize_workspace_key(dir), name.to_owned());
            }
        }

        // 1. Project Scope Filter Menu (deduplicated via canonical workspace keys)
        let mut seen_scope_keys: BTreeSet<String> = BTreeSet::new();
        let mut scope_dirs: Vec<(String, String)> = Vec::new();
        for ses in &self.sessions {
            let key = normalize_workspace_key(&ses.location.directory);
            if seen_scope_keys.insert(key.clone()) {
                scope_dirs.push((key, ses.location.directory.clone()));
            }
        }
        let active_scope_key = self
            .home_project_scope
            .as_deref()
            .map(normalize_workspace_key);

        let mut scope_actions = vec![GhostMenuItem::new(
            if active_scope_key.is_none() {
                "✓ All projects"
            } else {
                "All projects"
            },
            {
                let w = weak.clone();
                move |_, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.home_project_scope = None;
                        cx.notify();
                    });
                }
            },
        )];
        for (key, dir) in &scope_dirs {
            let w = weak.clone();
            let d = dir.clone();
            let label = project_display_name(dir, project_names.get(key).map(String::as_str));
            let mark = if active_scope_key.as_deref() == Some(key.as_str()) {
                "✓ "
            } else {
                ""
            };
            scope_actions.push(GhostMenuItem::new(format!("{mark}{label}"), move |_, cx| {
                let _ = w.update(cx, |app, cx| {
                    app.home_project_scope = Some(d.clone());
                    cx.notify();
                });
            }));
        }

        let scope_label = self
            .home_project_scope
            .as_deref()
            .map(|dir| {
                let key = normalize_workspace_key(dir);
                project_display_name(dir, project_names.get(&key).map(String::as_str))
            })
            .unwrap_or_else(|| "All projects".into());

        // Filter sessions by project scope + drilldown
        let filtered_sessions: Vec<&SessionInfo> = self
            .sessions
            .iter()
            .filter(|ses| {
                if let Some(scope_key) = active_scope_key.as_deref()
                    && normalize_workspace_key(&ses.location.directory) != scope_key
                {
                    return false;
                }
                match self.home_drilldown.as_deref() {
                    Some("running") => self.active_sessions.contains(&ses.id),
                    Some("attention") => self.attention_sessions.contains(&ses.id),
                    Some(model_filter) => ses
                        .model
                        .as_ref()
                        .and_then(|m| m.model_id.as_deref())
                        == Some(model_filter),
                    None => true,
                }
            })
            .collect();

        let running_count = self
            .sessions
            .iter()
            .filter(|s| self.active_sessions.contains(&s.id))
            .count();
        let attention_count = self
            .sessions
            .iter()
            .filter(|s| self.attention_sessions.contains(&s.id))
            .count();
        let total_cost: f64 = self.sessions.iter().filter_map(|s| s.cost).sum();
        let workers_online = self.workers.as_ref().map_or(0, online_worker_count);
        let workers_total = self.workers.as_ref().map_or(0, |w| w.workers.len());
        let harness_runs = self.harnesses.as_ref().map_or(0, |h| h.runs.len());
        let mcp_connected = self
            .mcp_servers
            .iter()
            .filter(|m| m.status_label() == "connected")
            .count();

        // Top 3 models by session count
        let mut model_counts: BTreeMap<String, usize> = BTreeMap::new();
        for ses in &self.sessions {
            if let Some(mid) = ses.model.as_ref().and_then(|m| m.model_id.as_ref()) {
                *model_counts.entry(mid.clone()).or_insert(0) += 1;
            }
        }
        let mut top_models: Vec<(String, usize)> = model_counts.into_iter().collect();
        top_models.sort_by_key(|a| std::cmp::Reverse(a.1));
        top_models.truncate(3);

        // Section 2: Activity KPI strip + drilldowns
        let activity_metrics = MetricStrip::new(a, "home-activity-strip", "Activity summary")
            .child(KpiCard::new(
                a,
                "home-kpi-ses",
                "Sessions",
                self.sessions.len().to_string(),
            ))
            .child(KpiCard::new(
                a,
                "home-kpi-run",
                "Running",
                running_count.to_string(),
            ))
            .child(KpiCard::new(
                a,
                "home-kpi-att",
                "Needs me",
                attention_count.to_string(),
            ))
            .child(KpiCard::new(
                a,
                "home-kpi-cost",
                "Total Spend",
                format!("${total_cost:.2}"),
            ));

        let mut drill_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(
                Button::new(a, "home-drill-running", format!("Running ({running_count})"))
                    .variant(if self.home_drilldown.as_deref() == Some("running") {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, _, cx| {
                        if app.home_drilldown.as_deref() == Some("running") {
                            app.home_drilldown = None;
                        } else {
                            app.home_drilldown = Some("running".into());
                        }
                        cx.notify();
                    })),
            )
            .child(
                Button::new(
                    a,
                    "home-drill-attention",
                    format!("Needs me ({attention_count})"),
                )
                .variant(if self.home_drilldown.as_deref() == Some("attention") {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Secondary
                })
                .size(ControlSize::Sm)
                .on_click(cx.listener(|app, _, _, cx| {
                    if app.home_drilldown.as_deref() == Some("attention") {
                        app.home_drilldown = None;
                    } else {
                        app.home_drilldown = Some("attention".into());
                    }
                    cx.notify();
                })),
            );
        for (idx, (mid, cnt)) in top_models.iter().enumerate() {
            let m_click = mid.clone();
            let active = self.home_drilldown.as_deref() == Some(mid.as_str());
            drill_row = drill_row.child(
                Button::new(
                    a,
                    SharedString::from(format!("home-drill-model-{idx}")),
                    format!("{} ({cnt})", truncate_chars(mid, 20)),
                )
                .variant(if active {
                    ButtonVariant::Primary
                } else {
                    ButtonVariant::Ghost
                })
                .size(ControlSize::Sm)
                .on_click(cx.listener(move |app, _, _, cx| {
                    if app.home_drilldown.as_deref() == Some(m_click.as_str()) {
                        app.home_drilldown = None;
                    } else {
                        app.home_drilldown = Some(m_click.clone());
                    }
                    cx.notify();
                })),
            );
        }
        if self.home_drilldown.is_some() {
            drill_row = drill_row.child(
                Button::new(a, "home-drill-clear", "Clear filter")
                    .variant(ButtonVariant::Ghost)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.home_drilldown = None;
                        cx.notify();
                    })),
            );
        }

        // Section 3: Runtime & Performance Telemetry KPI grid
        let daemon_status = match &self.connection {
            ConnectionState::Connected(_) => "Connected",
            ConnectionState::Connecting => "Connecting",
            ConnectionState::Disconnected(_) => "Offline",
        };
        let runtime_grid = MetricStrip::new(a, "home-runtime-strip", "Runtime telemetry")
            .child(KpiCard::new(
                a,
                "home-rt-srv",
                if self.sse_connected {
                    "Server (SSE Live)"
                } else {
                    "Server"
                },
                daemon_status,
            ))
            .child(KpiCard::new(
                a,
                "home-rt-wrk",
                "Workers (Local + K8s)",
                format!("{workers_online}/{workers_total}"),
            ))
            .child(KpiCard::new(
                a,
                "home-rt-hrn",
                "ACP Harnesses",
                harness_runs.to_string(),
            ))
            .child(KpiCard::new(
                a,
                "home-rt-mcp",
                "MCP Connected",
                format!("{mcp_connected}/{}", self.mcp_servers.len()),
            ))
            .child(KpiCard::new(
                a,
                "home-rt-wt",
                "Worktrees",
                self.worktrees.len().to_string(),
            ))
            .child(KpiCard::new(
                a,
                "home-rt-proj",
                "Projects",
                scope_dirs.len().to_string(),
            ));

        // Section 4: Day-grouped Sessions List (canonical DS Card + KitButton rows)
        let mut sessions_col = div().flex().flex_col().gap(s.gap_md());
        let buckets = ["Today", "Yesterday", "This week", "Older"];
        for bucket in buckets {
            let matching: Vec<&&SessionInfo> = filtered_sessions
                .iter()
                .filter(|s| {
                    session_day_bucket(s.time.as_ref().and_then(|t| t.updated.or(t.created)), now_ms)
                        == bucket
                })
                .take(15)
                .collect();
            if matching.is_empty() {
                continue;
            }
            sessions_col = sessions_col.child(Eyebrow::new(a, bucket));
            let mut bucket_card = Card::new(a)
                .id(SharedString::from(format!("home-bucket-{bucket}")))
                .padding(CardPadding::Sm);
            for ses in matching {
                let sid = ses.id.clone();
                let sid_open = sid.clone();
                let sid_arch = sid.clone();
                let running = self.active_sessions.contains(&sid);
                let attention = self.attention_sessions.contains(&sid);
                let title = truncate_chars(&session_display_title(ses), 46);
                let proj_key = normalize_workspace_key(&ses.location.directory);
                let proj = project_display_name(
                    &ses.location.directory,
                    project_names.get(&proj_key).map(String::as_str),
                );
                let age = format_relative_age(
                    ses.time.as_ref().and_then(|t| t.updated.or(t.created)),
                );
                let agent_name = ses.agent.clone().unwrap_or_else(|| "build".into());
                let running_label = ses
                    .time
                    .as_ref()
                    .and_then(|t| t.updated.or(t.created))
                    .map(|ts| {
                        format!(
                            "Running · {}",
                            format_elapsed_ms(now_ms.saturating_sub(ts) as i64)
                        )
                    })
                    .unwrap_or_else(|| "Running".into());
                let duration_label = ses.time.as_ref().and_then(|t| match (t.created, t.updated) {
                    (Some(c), Some(u)) if u > c => {
                        Some(format_elapsed_ms(u.saturating_sub(c) as i64))
                    }
                    _ => None,
                });
                let subtitle = match duration_label {
                    Some(dur) => format!("{proj} · {agent_name} · {dur}"),
                    None => format!("{proj} · {agent_name}"),
                };

                bucket_card = bucket_card.child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(4.))
                        .child(
                            KitButton::new(SharedString::from(format!("home-ses-{sid}")))
                                .ghost()
                                .compact()
                                .with_size(Size::XSmall)
                                .accessibility_label(format!("Open session {title}"))
                                .flex_1()
                                .min_w_0()
                                .h(px(46.))
                                .px(s.inset_sm())
                                .py(px(6.))
                                .rounded(a.radius())
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.page = Page::Threads;
                                    app.select_session(sid_open.clone(), window, cx);
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .min_w_0()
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
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .size(px(22.))
                                                        .flex_none()
                                                        .rounded(a.radius())
                                                        .bg(p.canvas.gpui())
                                                        .border_1()
                                                        .border_color(p.border.gpui())
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            Text::new(a, monogram(&proj))
                                                                .role(TextRole::Caption)
                                                                .medium(true),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .flex()
                                                        .flex_col()
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.))
                                                                .child(
                                                                    Text::new(a, title)
                                                                        .role(TextRole::Caption)
                                                                        .medium(true),
                                                                )
                                                                .when(attention, |r| {
                                                                    r.child(
                                                                        Badge::new(
                                                                            a,
                                                                            SharedString::from(
                                                                                format!(
                                                                                    "h-att-{sid}"
                                                                                ),
                                                                            ),
                                                                            "Needs input",
                                                                        )
                                                                        .tone(Tone::Warning),
                                                                    )
                                                                })
                                                                .when(!attention && running, |r| {
                                                                    r.child(
                                                                        StatusIndicator::new(
                                                                            a,
                                                                            running_label,
                                                                        )
                                                                        .tone(Tone::Success),
                                                                    )
                                                                }),
                                                        )
                                                        .child(
                                                            Text::new(a, subtitle)
                                                                .role(TextRole::Caption)
                                                                .muted(true),
                                                        ),
                                                ),
                                        )
                                        .when(!age.is_empty(), |r| {
                                            r.child(
                                                Text::new(a, age)
                                                    .role(TextRole::Caption)
                                                    .muted(true),
                                            )
                                        }),
                                ),
                        )
                        .child(icon_button(
                            a,
                            SharedString::from(format!("home-arch-{sid}")),
                            RcIcon::Trash,
                            "Archive session",
                            false,
                            false,
                            cx.listener(move |app, _, window, cx| {
                                app.archive_session(sid_arch.clone(), window, cx);
                            }),
                        )),
                );
            }
            sessions_col = sessions_col.child(bucket_card);
        }

        let has_filters = self.home_drilldown.is_some() || self.home_project_scope.is_some();
        let sessions_body = if filtered_sessions.is_empty() {
            let mut empty = EmptyState::new(a, "home-sessions-empty", "No matching sessions")
                .size(EmptyStateSize::Small)
                .description(if has_filters {
                    "Clear the active project scope or drilldown filter, or start a new session."
                } else {
                    "Start a new session or open a project folder to begin working with RedCode."
                })
                .action(
                    Button::new(a, "home-empty-new-session", "+ New Session")
                        .variant(ButtonVariant::Primary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.open_new_session_draft(window, cx);
                        })),
                );
            if has_filters {
                empty = empty.action(
                    Button::new(a, "home-empty-reset-filters", "Reset filters")
                        .variant(ButtonVariant::Secondary)
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.home_drilldown = None;
                            app.home_project_scope = None;
                            cx.notify();
                        })),
                );
            }
            empty.into_any_element()
        } else {
            sessions_col.into_any_element()
        };

        div()
            .id("home-dashboard-frame")
            .size_full()
            .bg(p.sunken.gpui())
            .p(px(6.))
            .child(
                div()
                    .id("home-dashboard-scroll")
                    .size_full()
                    .rounded(a.panel_radius())
                    .bg(p.canvas.gpui())
                    .border_1()
                    .border_color(p.border.gpui())
                    .overflow_y_scroll()
                    .p(s.inset_lg())
                    .flex()
                    .flex_col()
                    .gap(s.gap_lg())
                    // Header row via canonical DS PageHeading
                    .child(
                        PageHeading::new(a, "Home")
                            .eyebrow("Workspace Overview")
                            .description(format!(
                                "{} session{} across {} project{} · {}",
                                self.sessions.len(),
                                if self.sessions.len() == 1 { "" } else { "s" },
                                scope_dirs.len(),
                                if scope_dirs.len() == 1 { "" } else { "s" },
                                daemon_status,
                            ))
                            .action(ghost_chip_dropdown(
                                a,
                                "home-scope-dd",
                                None,
                                Some(RcIcon::Folder),
                                scope_label,
                                true,
                                false,
                                "Filter dashboard by project",
                                Anchor::TopLeft,
                                scope_actions,
                            ))
                            .action(
                                Button::new(a, "home-open-folder", "Open Project…")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.choose_project_folder(window, cx);
                                    })),
                            )
                            .action(
                                Button::new(a, "home-new-session", "+ New Session")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.open_new_session_draft(window, cx);
                                    })),
                            ),
                    )
                    // Activity section
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .child(Eyebrow::new(a, "Activity & Drilldowns"))
                            .child(activity_metrics)
                            .child(drill_row),
                    )
                    // Runtime section
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(Eyebrow::new(a, "Runtime & Fleet Telemetry"))
                                    .child(
                                        Button::new(a, "home-runtime-details", "Memory & Hosts →")
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(|app, _, window, cx| {
                                                app.page = Page::Harnesses;
                                                app.select_agents_view(
                                                    AgentsView::Memory,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                            .child(runtime_grid),
                    )
                    // Sessions section
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .child(Eyebrow::new(
                                a,
                                format!("Sessions ({})", filtered_sessions.len()),
                            ))
                            .child(sessions_body),
                    ),
            )
            .into_any_element()
    }
}
