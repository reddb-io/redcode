//! M6 — Central `Agents` Hub covering all 12 views from `agents-menu-model.ts`
//! (Execution: sessions, tasks, automations, inbox, harness, usage;
//!  Workspaces: project-environments, environments, worktrees;
//!  Infrastructure: servers, hosts, memory).

use crate::app::RedcodeDesktop;
use crate::icons::{RcIcon, icon_button};
use crate::state::{
    AgentsView, build_tunnel_connect_command, directory_basename, harness_driver_label,
    online_worker_count, session_display_title, truncate_chars, tunnel_worker_count,
};
use redcode_app::session_ui::components::clock::{format_elapsed, now as clock_now};
use redcode_app::shell::navigation::agents_menu_model::{AGENT_GROUPS, AgentView, agent_label};
use redcode_app::ui::context::i18n::use_i18n;
use redcode_app::util::monitor_label::{MonitorDescriptor, monitor_label};
use redcode_app::util::redact::{redact, redact_deep, redact_urls};
use redcode_client::PermissionReply;
use reddb_design_system_gpui::{
    Appearance, ControlSize, SeriesRole, TextRole,
    app::{
        ActivityFeed, ActivityItem, EntityJourney, PageHeading, Pill, PropertyPanel,
        SidebarNavigation, TaskCard, TaskList,
    },
    base::{
        Badge, Button, ButtonVariant, Card, CardPadding, CodeBlock, EmptyState, Eyebrow, Heading,
        Meter, Progress, RadialProgress, StatusIndicator, Switch, Text, Tone,
    },
    data::{
        BarCategory, BarChart, BreakdownBar, BreakdownItem, ChartSize, CompositeChart, KpiCard,
        MetricStrip, Sparkline, SparklineVariant, TimeSeries, TimeSeriesDataset, TimeSeriesPoint,
    },
    gpui::{
        component::{
            Selectable as _, Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use serde_json::Value;

fn agents_view_icon(view: AgentsView) -> RcIcon {
    match view {
        AgentsView::Sessions => RcIcon::Activity,
        AgentsView::Tasks => RcIcon::Check,
        AgentsView::Automations => RcIcon::Clock,
        AgentsView::Inbox => RcIcon::Bell,
        AgentsView::Harness => RcIcon::Console,
        AgentsView::Usage => RcIcon::Sparkles,
        AgentsView::ProjectEnvironments => RcIcon::Folder,
        AgentsView::Environments => RcIcon::Layers,
        AgentsView::Worktrees => RcIcon::Worktree,
        AgentsView::Servers => RcIcon::Server,
        AgentsView::Hosts => RcIcon::Monitor,
        AgentsView::Memory => RcIcon::Cpu,
    }
}

fn map_agent_view(view: AgentView) -> AgentsView {
    match view {
        AgentView::Sessions => AgentsView::Sessions,
        AgentView::Tasks => AgentsView::Tasks,
        AgentView::Automations => AgentsView::Automations,
        AgentView::Inbox => AgentsView::Inbox,
        AgentView::Harness => AgentsView::Harness,
        AgentView::Usage => AgentsView::Usage,
        AgentView::ProjectEnvironments => AgentsView::ProjectEnvironments,
        AgentView::Environments => AgentsView::Environments,
        AgentView::Worktrees => AgentsView::Worktrees,
        AgentView::Servers => AgentsView::Servers,
        AgentView::Hosts => AgentsView::Hosts,
        AgentView::Memory => AgentsView::Memory,
    }
}

fn resolved_group_label(key: &str) -> String {
    let translated = use_i18n().t(key, None);
    if translated != key && !translated.is_empty() {
        return translated;
    }
    match key {
        "agents.group.execution" => "Execution".to_owned(),
        "agents.group.workspaces" => "Workspaces".to_owned(),
        "agents.group.infrastructure" => "Infrastructure".to_owned(),
        other => other.to_owned(),
    }
}

fn resolved_agent_label(view: AgentView, desktop_view: AgentsView) -> String {
    let key = agent_label(view);
    if !key.is_empty() {
        let translated = use_i18n().t(key, None);
        if translated != key && !translated.is_empty() {
            return translated;
        }
    }
    desktop_view.label().to_owned()
}

/// Redacts recognized tokens, credentials, and URL query/userinfo secrets before display.
fn sanitize_text(raw: &str) -> String {
    redact(&redact_urls(raw))
}

/// Deep-redacts a JSON payload and returns a bounded pretty-printed string safe for screen display.
fn sanitize_json_pretty(value: &Value, max_chars: usize) -> String {
    let safe_value = redact_deep(value);
    let pretty = serde_json::to_string_pretty(&safe_value).unwrap_or_default();
    let scrubbed = sanitize_text(&pretty);
    scrubbed.chars().take(max_chars).collect()
}

fn format_elapsed_ms_i18n(ms: i64) -> String {
    let i18n = use_i18n();
    format_elapsed(ms.max(0), &i18n)
}

fn format_elapsed_since(epoch_ms: Option<u64>) -> Option<String> {
    let ts = i64::try_from(epoch_ms?).ok()?;
    let delta = clock_now().saturating_sub(ts).max(0);
    Some(format_elapsed_ms_i18n(delta))
}

fn format_remaining_until(epoch_ms: u64) -> Option<String> {
    let target = i64::try_from(epoch_ms).ok()?;
    let delta = target.saturating_sub(clock_now());
    if delta <= 0 {
        return None;
    }
    Some(format_elapsed_ms_i18n(delta))
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn extract_percent_metric(value: &Value, paths: &[&[&str]]) -> Option<f64> {
    for path in paths {
        let mut cursor = value;
        for &segment in *path {
            if let Some(next) = cursor.get(segment) {
                cursor = next;
            } else {
                cursor = &Value::Null;
                break;
            }
        }
        if let Some(num) = cursor.as_f64().filter(|n| n.is_finite()) {
            return Some(num.clamp(0.0, 100.0));
        }
    }
    None
}

impl RedcodeDesktop {
    pub fn render_agents_hub_page(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let surface_a = a.with_control_size(ControlSize::Sm);
        let a = &surface_a;
        let p = a.palette();
        let s = a.spatial();

        let mut nav = div()
            .id("agents-hub-nav")
            .w(px(224.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.border.gpui())
            .bg(p.navigation.gpui())
            .flex()
            .flex_col()
            .gap(s.gap_sm());

        for (group_idx, group) in AGENT_GROUPS.iter().enumerate() {
            let mut section = SidebarNavigation::new(
                a,
                SharedString::from(format!("agents-nav-group-{group_idx}")),
            )
            .title(resolved_group_label(group.label));

            for &agent_view in group.views {
                let desktop_view = map_agent_view(agent_view);
                let label = resolved_agent_label(agent_view, desktop_view);
                section = section.child(self.render_agents_nav_btn(a, desktop_view, label, cx));
            }
            nav = nav.child(section);
        }

        let content = match self.agents_view {
            AgentsView::Sessions => self.render_agents_sessions(a, cx),
            AgentsView::Tasks => self.render_agents_tasks(a, cx),
            AgentsView::Automations => self.render_agents_automations(a, cx),
            AgentsView::Inbox => self.render_agents_inbox(a, cx),
            AgentsView::Harness => self.render_agents_harness(a, cx),
            AgentsView::Usage => self.render_agents_usage(a, cx),
            AgentsView::ProjectEnvironments => self.render_agents_project_envs(a, cx),
            AgentsView::Environments => self.render_agents_worker_envs(a, cx),
            AgentsView::Worktrees => self.render_agents_worktrees(a, cx),
            AgentsView::Servers => self.render_agents_servers(a, cx),
            AgentsView::Hosts => self.render_agents_hosts(a, cx),
            AgentsView::Memory => self.render_agents_memory(a, cx),
        };

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .bg(p.canvas.gpui())
            .flex()
            .child(nav)
            .child(
                div()
                    .id("agents-hub-body")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .p(s.inset_lg())
                    .child(content),
            )
            .into_any_element()
    }

    fn agents_nav_count(&self, view: AgentsView) -> Option<(usize, Tone)> {
        match view {
            AgentsView::Sessions if !self.active_sessions.is_empty() => {
                Some((self.active_sessions.len(), Tone::Success))
            }
            AgentsView::Tasks if !self.active_session.todos.is_empty() => {
                Some((self.active_session.todos.len(), Tone::Info))
            }
            AgentsView::Inbox => {
                let total = self.global_permissions.len() + self.global_forms.len();
                (total > 0).then_some((total, Tone::Warning))
            }
            AgentsView::Harness => {
                let runs = self.harnesses.as_ref().map_or(0, |snap| snap.runs.len());
                (runs > 0).then_some((runs, Tone::Info))
            }
            _ => None,
        }
    }

    fn render_agents_nav_btn(
        &self,
        a: &Appearance,
        view: AgentsView,
        label: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();
        let selected = self.agents_view == view;
        let nav_height = a.control_height(Some(ControlSize::Sm));
        let badge_info = self.agents_nav_count(view);

        let row_content = div()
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
                    .gap(s.gap_sm())
                    .child(agents_view_icon(view).render(px(14.)))
                    .child(
                        Text::new(a, label.clone())
                            .role(TextRole::Caption)
                            .medium(selected)
                            .muted(!selected),
                    ),
            )
            .when_some(badge_info, |row, (count, tone)| {
                row.child(
                    Badge::new(
                        a,
                        SharedString::from(format!("agents-nav-badge-{}", view.id())),
                        count.to_string(),
                    )
                    .tone(tone),
                )
            });

        KitButton::new(SharedString::from(format!("agents-nav-{}", view.id())))
            .accessibility_label(label)
            .ghost()
            .selected(selected)
            .compact()
            .with_size(Size::Size(nav_height))
            .w_full()
            .h(nav_height)
            .px(s.inset_sm())
            .rounded(a.radius())
            .bg(if selected {
                p.selected.gpui()
            } else {
                transparent_black()
            })
            .text_color(if selected {
                p.ink.gpui()
            } else {
                p.muted.gpui()
            })
            .on_click(cx.listener(move |app, _, window, cx| {
                app.select_agents_view(view, window, cx);
            }))
            .child(row_content)
            .into_any_element()
    }

    // ---------- 1. sessions (Fleet view) ----------
    fn render_agents_sessions(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let total_cost: f64 = self.sessions.iter().filter_map(|ses| ses.cost).sum();
        let running = self.active_sessions.len();
        let attention = self.attention_sessions.len();
        let idle = self
            .sessions
            .len()
            .saturating_sub(running)
            .saturating_sub(attention);

        let journey = EntityJourney::new(a)
            .stage(
                format!("Running ({running})"),
                if running > 0 {
                    Tone::Success
                } else {
                    Tone::Neutral
                },
            )
            .stage(
                format!("Needs Input ({attention})"),
                if attention > 0 {
                    Tone::Warning
                } else {
                    Tone::Neutral
                },
            )
            .stage(
                format!("Idle ({idle})"),
                if idle > 0 { Tone::Info } else { Tone::Neutral },
            )
            .stage(format!("Fleet Total ({})", self.sessions.len()), Tone::Neutral);

        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Sessions Fleet")
                    .eyebrow("EXECUTION")
                    .description("All active, waiting, and recent agent sessions across projects.")
                    .action(
                        Button::new(a, "btn-fleet-new-ses", "+ New Session")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.open_new_session_draft(window, cx);
                            })),
                    )
                    .action(
                        Button::new(
                            a,
                            "btn-fleet-att-only",
                            if self.fleet_attention_only {
                                "Showing Needs Attention"
                            } else {
                                "Needs Attention Only"
                            },
                        )
                        .variant(if self.fleet_attention_only {
                            ButtonVariant::Secondary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.fleet_attention_only = !app.fleet_attention_only;
                            cx.notify();
                        })),
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-sessions",
                        RcIcon::Refresh,
                        "Refresh sessions",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Sessions, window, cx);
                        }),
                    )),
            )
            .child(a.field(
                "fleet-search-input",
                &self.fleet_search_input,
                "Search fleet sessions",
            ))
            .child(
                MetricStrip::new(a, "fleet-metrics", "Fleet metrics")
                    .child(KpiCard::new(
                        a,
                        "kpi-ses-total",
                        "Sessions",
                        self.sessions.len().to_string(),
                    ))
                    .child(KpiCard::new(
                        a,
                        "kpi-ses-run",
                        "Running",
                        running.to_string(),
                    ))
                    .child(KpiCard::new(
                        a,
                        "kpi-ses-att",
                        "Needs Input",
                        attention.to_string(),
                    ))
                    .child(KpiCard::new(
                        a,
                        "kpi-ses-cost",
                        "Total Spend",
                        format!("${total_cost:.2}"),
                    )),
            )
            .child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Fleet Execution Lifecycle"))
                    .child(journey),
            );

        let fleet_needle = self
            .fleet_search_input
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let filtered_sessions: Vec<&redcode_client::SessionInfo> = self
            .sessions
            .iter()
            .filter(|ses| {
                if self.fleet_attention_only && !self.attention_sessions.contains(&ses.id) {
                    return false;
                }
                if fleet_needle.is_empty() {
                    return true;
                }
                session_display_title(ses)
                    .to_lowercase()
                    .contains(&fleet_needle)
                    || ses.location.directory.to_lowercase().contains(&fleet_needle)
                    || ses
                        .agent
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&fleet_needle)
            })
            .collect();

        if filtered_sessions.is_empty() {
            root = root.child(
                EmptyState::new(a, "fleet-empty", "No matching agent sessions")
                    .description("Adjust search/filter or start a new session to track live runs here."),
            );
        } else {
            for ses in filtered_sessions.into_iter().take(150) {
                let sid = ses.id.clone();
                let sid_arch = sid.clone();
                let sid_steer_toggle = sid.clone();
                let sid_int = sid.clone();
                let is_child = ses.parent_id.is_some();
                let is_running = self.active_sessions.contains(&sid);
                let needs_att = self.attention_sessions.contains(&sid);
                let steering_this = self.fleet_steer_session_id.as_deref() == Some(sid.as_str());
                let safe_title = sanitize_text(&session_display_title(ses));
                let elapsed_label = ses
                    .time
                    .as_ref()
                    .and_then(|t| {
                        if is_running {
                            format_elapsed_since(t.created)
                        } else {
                            format_elapsed_since(t.updated.or(t.created))
                        }
                    })
                    .map(|dur| {
                        if is_running {
                            format!("running {dur}")
                        } else {
                            format!("{dur} ago")
                        }
                    });
                let subtitle = match elapsed_label {
                    Some(ref age) => format!(
                        "{} · {} · ${:.2} · {age}",
                        directory_basename(&ses.location.directory),
                        ses.agent.as_deref().unwrap_or("build"),
                        ses.cost.unwrap_or(0.0)
                    ),
                    None => format!(
                        "{} · {} · ${:.2}",
                        directory_basename(&ses.location.directory),
                        ses.agent.as_deref().unwrap_or("build"),
                        ses.cost.unwrap_or(0.0)
                    ),
                };

                let mut ses_card = Card::new(a).padding(CardPadding::Sm).child(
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
                                .flex_col()
                                .child(
                                    Text::new(
                                        a,
                                        if is_child {
                                            format!("↳ {safe_title}")
                                        } else {
                                            safe_title
                                        },
                                    )
                                    .role(TextRole::Body)
                                    .medium(true),
                                )
                                .child(Text::new(a, subtitle).role(TextRole::Caption).muted(true)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .child(
                                    Pill::new(
                                        a,
                                        ses.agent.clone().unwrap_or_else(|| "build".into()),
                                    )
                                    .tone(Tone::Neutral),
                                )
                                .when(needs_att, |r| {
                                    r.child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("fl-att-{sid}")),
                                            "Needs input",
                                        )
                                        .tone(Tone::Warning),
                                    )
                                })
                                .when(!needs_att && is_running, |r| {
                                    r.child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("fl-run-{sid}")),
                                            "Running",
                                        )
                                        .tone(Tone::Success),
                                    )
                                })
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("fl-steer-{sid}")),
                                        "Steer",
                                    )
                                    .variant(if steering_this {
                                        ButtonVariant::Secondary
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        if app.fleet_steer_session_id.as_deref()
                                            == Some(sid_steer_toggle.as_str())
                                        {
                                            app.fleet_steer_session_id = None;
                                        } else {
                                            app.fleet_steer_session_id =
                                                Some(sid_steer_toggle.clone());
                                            app.fleet_steer_input
                                                .update(cx, |st, cx| st.focus(window, cx));
                                        }
                                        cx.notify();
                                    })),
                                )
                                .when(is_running, |r| {
                                    r.child(icon_button(
                                        a,
                                        SharedString::from(format!("fl-stop-{sid}")),
                                        RcIcon::Stop,
                                        "Interrupt running session",
                                        false,
                                        false,
                                        cx.listener(move |app, _, window, cx| {
                                            app.interrupt_session_by_id(
                                                sid_int.clone(),
                                                window,
                                                cx,
                                            );
                                        }),
                                    ))
                                })
                                .child(icon_button(
                                    a,
                                    SharedString::from(format!("fl-open-{sid}")),
                                    RcIcon::ArrowRight,
                                    "Open session",
                                    false,
                                    false,
                                    cx.listener(move |app, _, window, cx| {
                                        app.select_session(sid.clone(), window, cx);
                                    }),
                                ))
                                .child(icon_button(
                                    a,
                                    SharedString::from(format!("fl-arch-{sid_arch}")),
                                    RcIcon::Trash,
                                    "Archive session",
                                    false,
                                    false,
                                    cx.listener(move |app, _, window, cx| {
                                        app.archive_session(sid_arch.clone(), window, cx);
                                    }),
                                )),
                        ),
                );
                if steering_this {
                    let s_steer = ses.id.clone();
                    let s_queue = ses.id.clone();
                    ses_card = ses_card.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .child(div().flex_1().min_w_0().child(a.field(
                                SharedString::from(format!("fl-steer-in-{}", ses.id)),
                                &self.fleet_steer_input,
                                "Follow-up prompt",
                            )))
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("fl-send-steer-{}", ses.id)),
                                    "Steer Now",
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.steer_or_queue_session_from_hub(
                                        s_steer.clone(),
                                        redcode_client::PromptDelivery::Steer,
                                        window,
                                        cx,
                                    );
                                })),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("fl-send-queue-{}", ses.id)),
                                    "Queue",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.steer_or_queue_session_from_hub(
                                        s_queue.clone(),
                                        redcode_client::PromptDelivery::Queue,
                                        window,
                                        cx,
                                    );
                                })),
                            ),
                    );
                }
                root = root.child(div().when(is_child, |d| d.pl(px(20.))).child(ses_card));
            }
        }

        if !self.active_session.monitors.is_empty() {
            root = root.child(Eyebrow::new(a, "Active Background Monitors"));
            for (idx, mon) in self.active_session.monitors.iter().enumerate() {
                let cmd = mon
                    .summary
                    .as_deref()
                    .or(mon.name.as_deref())
                    .unwrap_or("");
                let label = monitor_label(MonitorDescriptor {
                    id: &mon.id,
                    command: cmd,
                });
                let status = mon.status.as_deref().unwrap_or("active");
                let tone = match status {
                    "running" | "active" | "healthy" => Tone::Success,
                    "failed" | "error" => Tone::Danger,
                    "paused" | "warning" => Tone::Warning,
                    _ => Tone::Info,
                };
                root = root.child(
                    Card::new(a).padding(CardPadding::Sm).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, label)
                                    .role(TextRole::Code)
                                    .medium(true),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .when_some(mon.kind.clone(), |row, kind| {
                                        row.child(Pill::new(a, kind).tone(Tone::Neutral))
                                    })
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("hub-mon-{idx}")),
                                            status.to_owned(),
                                        )
                                        .tone(tone),
                                    ),
                            ),
                    ),
                );
            }
        }

        let activity_items: Vec<ActivityItem> = self
            .sessions
            .iter()
            .take(8)
            .map(|ses| {
                let is_running = self.active_sessions.contains(&ses.id);
                let needs_att = self.attention_sessions.contains(&ses.id);
                let tone = if needs_att {
                    Tone::Warning
                } else if is_running {
                    Tone::Success
                } else {
                    Tone::Info
                };
                let verb = if needs_att {
                    "needs approval on"
                } else if is_running {
                    "running"
                } else {
                    "updated"
                };
                let title = truncate_chars(&sanitize_text(&session_display_title(ses)), 48);
                let project = directory_basename(&ses.location.directory);
                let ts = ses
                    .time
                    .as_ref()
                    .and_then(|t| t.updated.or(t.created))
                    .and_then(|ms| format_elapsed_since(Some(ms)))
                    .map(|dur| format!("{dur} ago"))
                    .unwrap_or_else(|| "Recent".into());
                ActivityItem {
                    actor: SharedString::from(ses.agent.clone().unwrap_or_else(|| "build".into())),
                    action: SharedString::from(format!("{verb} \"{title}\" · {project}")),
                    timestamp: SharedString::from(ts),
                    tone,
                }
            })
            .collect();

        root = root.child(
            Card::new(a)
                .child(Eyebrow::new(a, "Recent Fleet Activity"))
                .child(ActivityFeed::new(a, activity_items)),
        );

        root.into_any_element()
    }

    // ---------- 2. tasks (Task graph & reconciliation) ----------
    fn render_agents_tasks(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let total_tasks = self.active_session.todos.len();
        let in_progress = self
            .active_session
            .todos
            .iter()
            .filter(|t| t.status == "in_progress")
            .count();
        let blocked = self
            .active_session
            .todos
            .iter()
            .filter(|t| t.status == "blocked")
            .count();
        let completed = self
            .active_session
            .todos
            .iter()
            .filter(|t| t.status == "completed")
            .count();

        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Tasks & Worktree Integration")
                    .eyebrow("EXECUTION")
                    .description(
                        "Persisted session task graph, blockers, and delegated assignments.",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-tasks",
                        RcIcon::Refresh,
                        "Refresh task graph",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Tasks, window, cx);
                        }),
                    )),
            );

        if total_tasks == 0 && self.task_graph.is_none() {
            root = root.child(
                EmptyState::new(a, "tasks-empty", "No active tasks in selected session")
                    .description("Tasks created via todowrite appear here with dependency state."),
            );
        } else {
            if total_tasks > 0 {
                let pct = (completed as f32 / total_tasks as f32) * 100.0;
                let waiting = total_tasks
                    .saturating_sub(completed)
                    .saturating_sub(in_progress)
                    .saturating_sub(blocked);
                let dist_items = vec![
                    BreakdownItem::new("tsk-done", "Completed", completed as f64)
                        .series(SeriesRole::One),
                    BreakdownItem::new("tsk-prog", "In Progress", in_progress as f64)
                        .series(SeriesRole::Two),
                    BreakdownItem::new("tsk-blk", "Blocked", blocked as f64)
                        .series(SeriesRole::Three),
                    BreakdownItem::new("tsk-wait", "Waiting", waiting as f64)
                        .series(SeriesRole::Four),
                ];
                let mut ses_pills = div().flex().flex_wrap().gap(px(4.));
                for (si, ses) in self.sessions.iter().take(8).enumerate() {
                    let s_pick = ses.id.clone();
                    let active = self.selected_session_id.as_deref() == Some(ses.id.as_str());
                    ses_pills = ses_pills.child(
                        Button::new(
                            a,
                            SharedString::from(format!("tsk-ses-{si}")),
                            truncate_chars(&session_display_title(ses), 22),
                        )
                        .variant(if active {
                            ButtonVariant::Secondary
                        } else {
                            ButtonVariant::Ghost
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, window, cx| {
                            app.select_session(s_pick.clone(), window, cx);
                            app.page = crate::state::Page::Harnesses;
                            app.select_agents_view(AgentsView::Tasks, window, cx);
                        })),
                    );
                }
                root = root
                    .child(ses_pills)
                    .child(
                        MetricStrip::new(a, "tasks-metrics", "Task summary")
                            .child(KpiCard::new(
                                a,
                                "kpi-t-total",
                                "Total Tasks",
                                total_tasks.to_string(),
                            ))
                            .child(KpiCard::new(
                                a,
                                "kpi-t-prog",
                                "In Progress",
                                in_progress.to_string(),
                            ))
                            .child(KpiCard::new(
                                a,
                                "kpi-t-blk",
                                "Blocked",
                                blocked.to_string(),
                            ))
                            .child(KpiCard::new(
                                a,
                                "kpi-t-done",
                                "Completed",
                                completed.to_string(),
                            )),
                    )
                    .child(
                        Card::new(a)
                            .child(
                                Progress::new(
                                    a,
                                    "hub-tasks-progress",
                                    "Task Graph Completion",
                                    Some(pct),
                                )
                                .tone(if completed == total_tasks {
                                    Tone::Success
                                } else if blocked > 0 {
                                    Tone::Warning
                                } else {
                                    Tone::Info
                                })
                                .summary(true),
                            )
                            .when_some(
                                BreakdownBar::new(
                                    a,
                                    "hub-tasks-dist-bar",
                                    "Task status distribution",
                                    dist_items,
                                )
                                .ok(),
                                |c, bar| c.child(bar),
                            ),
                    );

                let mut task_list =
                    TaskList::new(a).title(format!("Session Tasks ({total_tasks})"));
                for (t_idx, todo) in self.active_session.todos.iter().take(40).enumerate() {
                    let tone = match todo.status.as_str() {
                        "completed" => Tone::Success,
                        "in_progress" => Tone::Info,
                        "blocked" => Tone::Warning,
                        _ => Tone::Neutral,
                    };
                    let assignee = todo
                        .phase
                        .as_deref()
                        .filter(|p| !p.trim().is_empty())
                        .map(|p| format!("Phase: {}", sanitize_text(p)))
                        .unwrap_or_else(|| "Unassigned phase".into());
                    let deps_txt = if todo.dependencies.is_empty() {
                        "0 deps".into()
                    } else {
                        format!("deps: {}", todo.dependencies.join(", "))
                    };
                    let meta = format!("priority: {} · {deps_txt}", todo.priority);
                    let tid_opt = todo.id.clone();
                    let card_el = TaskCard::new(
                        a,
                        truncate_chars(&sanitize_text(todo.display_label()), 80),
                        todo.status.clone(),
                    )
                    .tone(tone)
                    .assignee(assignee)
                    .meta(meta);
                    if let Some(tid) = tid_opt {
                        let tid_apply = tid.clone();
                        task_list = task_list.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .child(card_el)
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("tsk-prep-{t_idx}")),
                                                "Prepare Integration",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.todo_integration_action(
                                                    tid.clone(),
                                                    false,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        )
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("tsk-apply-{t_idx}")),
                                                "Apply to Worktree",
                                            )
                                            .variant(ButtonVariant::Secondary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.todo_integration_action(
                                                    tid_apply.clone(),
                                                    true,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        ),
                                ),
                        );
                    } else {
                        task_list = task_list.child(card_el);
                    }
                }
                root = root.child(task_list);
            }

            if let Some(ref graph) = self.task_graph {
                root = root
                    .child(Eyebrow::new(a, "Dependency Graph (/todo/graph)"))
                    .child(
                        CodeBlock::new(a, "task-graph-json", sanitize_json_pretty(graph, 4000))
                            .language("json"),
                    );
            }
        }
        root.into_any_element()
    }

    // ---------- 3. automations ----------
    fn render_agents_automations(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Automations")
                    .eyebrow("EXECUTION")
                    .description(
                        "Recurring scheduled agent prompts (including autonomous PR review loops).",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-auto",
                        RcIcon::Refresh,
                        "Refresh automations",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Automations, window, cx);
                        }),
                    )),
            )
            .child(
                Card::new(a)
                    .child(Heading::new(a, "Create Automation").level(4))
                    .child(a.field("auto-name", &self.automation_name_input, "Name"))
                    .child(a.field(
                        "auto-schedule",
                        &self.automation_schedule_input,
                        "Cron schedule",
                    ))
                    .child(a.field(
                        "auto-prompt",
                        &self.automation_prompt_input,
                        "Prompt",
                    ))
                    .child(
                        div().flex().gap(s.gap_sm()).child(
                            Button::new(a, "btn-create-auto", "Create Automation")
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.create_automation_from_inputs(window, cx);
                                })),
                        ),
                    ),
            );

        if self.automations.is_empty() {
            root = root.child(
                EmptyState::new(a, "auto-empty", "No automations configured")
                    .description("Create one above to run recurring tasks on the RedCode daemon."),
            );
        } else {
            for (idx, auto) in self.automations.iter().enumerate() {
                let display_name = sanitize_text(auto.name.as_deref().unwrap_or(&auto.id));
                let schedule = auto.schedule.as_deref().unwrap_or("manual");
                let prompt_preview =
                    truncate_chars(&sanitize_text(auto.prompt.as_deref().unwrap_or("")), 72);
                let status_text = auto.status.as_deref().unwrap_or(if auto.enabled == Some(false) {
                    "paused"
                } else {
                    "active"
                });
                let tone = match status_text {
                    "active" | "running" => Tone::Success,
                    "paused" | "disabled" => Tone::Warning,
                    "error" | "failed" => Tone::Danger,
                    _ => Tone::Info,
                };
                let is_enabled = auto.enabled != Some(false) && status_text != "paused";
                let aid_toggle = auto.id.clone();
                let aid_del = auto.id.clone();
                let auto_sid = auto
                    .session_id
                    .clone()
                    .or_else(|| self.selected_session_id.clone());
                root = root.child(
                    Card::new(a).padding(CardPadding::Sm).child(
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
                                    .flex_col()
                                    .child(
                                        Text::new(a, display_name)
                                            .role(TextRole::Body)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(a, prompt_preview)
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(Pill::new(a, schedule.to_owned()).tone(Tone::Neutral))
                                    .child(
                                        Badge::new(
                                            a,
                                            SharedString::from(format!("auto-st-{idx}")),
                                            status_text.to_owned(),
                                        )
                                        .tone(tone),
                                    )
                                    .when_some(auto_sid.clone(), |row, sid_tog| {
                                        row.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("auto-tog-{idx}")),
                                                if is_enabled { "Pause" } else { "Resume" },
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.toggle_hub_automation(
                                                    sid_tog.clone(),
                                                    aid_toggle.clone(),
                                                    !is_enabled,
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        )
                                    })
                                    .when_some(auto_sid.clone(), |row, sid_del| {
                                        row.child(icon_button(
                                            a,
                                            SharedString::from(format!("auto-del-{idx}")),
                                            RcIcon::Trash,
                                            "Delete automation",
                                            false,
                                            false,
                                            cx.listener(move |app, _, window, cx| {
                                                app.delete_hub_automation(
                                                    sid_del.clone(),
                                                    aid_del.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        ))
                                    })
                                    .when_some(auto_sid, |row, sid_go| {
                                        row.child(icon_button(
                                            a,
                                            SharedString::from(format!("auto-go-{idx}")),
                                            RcIcon::ArrowRight,
                                            "Open session",
                                            false,
                                            false,
                                            cx.listener(move |app, _, window, cx| {
                                                app.select_session(sid_go.clone(), window, cx);
                                            }),
                                        ))
                                    }),
                            ),
                    ),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 4. inbox (Unified pending permissions & forms across ALL sessions) ----------
    fn render_agents_inbox(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Unified Inbox")
                    .eyebrow("EXECUTION")
                    .description(
                        "Every pending permission, checkpoint, and decision form across sessions.",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-inbox",
                        RcIcon::Refresh,
                        "Refresh inbox",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Inbox, window, cx);
                        }),
                    )),
            )
            .child(
                MetricStrip::new(a, "inbox-metrics", "Pending approvals")
                    .child(KpiCard::new(
                        a,
                        "kpi-ibx-perm",
                        "Pending Permissions",
                        self.global_permissions.len().to_string(),
                    ))
                    .child(KpiCard::new(
                        a,
                        "kpi-ibx-form",
                        "Decision Forms",
                        self.global_forms.len().to_string(),
                    )),
            )
            .child(
                Card::new(a).child(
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
                                    Text::new(a, "Auto-approve Tool Permissions")
                                        .role(TextRole::Body)
                                        .medium(true),
                                )
                                .child(
                                    Text::new(
                                        a,
                                        "Automatically accept incoming tool permission prompts while enabled.",
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                ),
                        )
                        .child(
                            Switch::new(
                                a,
                                "hub-inbox-auto-approve",
                                if self.auto_approve {
                                    "Enabled"
                                } else {
                                    "Manual"
                                },
                                self.auto_approve,
                            )
                            .on_change(cx.listener(|app, checked: &bool, window, cx| {
                                if app.auto_approve != *checked {
                                    app.toggle_auto_approve(window, cx);
                                }
                            })),
                        ),
                ),
            );

        if self.global_permissions.is_empty() && self.global_forms.is_empty() {
            root = root.child(
                EmptyState::new(a, "inbox-empty", "Inbox clear")
                    .description("No sessions are waiting for permission or human input."),
            );
        } else {
            for perm in &self.global_permissions {
                let sid = perm.session_id.clone();
                let sid_open = sid.clone();
                let rid = perm.id.clone();
                let rid_deny = rid.clone();
                let sid_deny = sid.clone();
                let rid_always = rid.clone();
                let sid_always = sid.clone();
                let is_protected = crate::state::is_protected_permission(perm);
                let detail = match perm.message.as_deref() {
                    Some(msg) => sanitize_text(msg),
                    None => sanitize_text(&perm.resources.join(", ")),
                };
                root = root.child(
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
                                    .flex_col()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                Text::new(
                                                    a,
                                                    format!("Permission · {}", sanitize_text(&perm.action)),
                                                )
                                                .role(TextRole::Body)
                                                .medium(true),
                                            )
                                            .when(is_protected, |r| {
                                                r.child(
                                                    Badge::new(
                                                        a,
                                                        SharedString::from(format!("ibx-prot-{}", perm.id)),
                                                        "Protected",
                                                    )
                                                    .tone(Tone::Warning),
                                                )
                                            }),
                                    )
                                    .child(Text::new(a, detail).role(TextRole::Caption).muted(true)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("ibx-ok-{}", perm.id)),
                                            "Once",
                                        )
                                        .variant(ButtonVariant::Primary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.reply_permission_for_session(
                                                sid.clone(),
                                                rid.clone(),
                                                PermissionReply::Once,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .when(!is_protected, |row| {
                                        row.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("ibx-alw-{}", perm.id)),
                                                "Always",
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
                                        )
                                    })
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("ibx-no-{}", perm.id)),
                                            "Deny",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.reply_permission_for_session(
                                                sid_deny.clone(),
                                                rid_deny.clone(),
                                                PermissionReply::Reject,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(icon_button(
                                        a,
                                        SharedString::from(format!("ibx-go-{}", perm.id)),
                                        RcIcon::ArrowRight,
                                        "Open session",
                                        false,
                                        false,
                                        cx.listener(move |app, _, window, cx| {
                                            app.select_session(sid_open.clone(), window, cx);
                                        }),
                                    )),
                            ),
                    ),
                );
            }

            for form in &self.global_forms {
                let sid = form.session_id.clone();
                root = root.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    Text::new(a, format!("Session {}", form.session_id))
                                        .role(TextRole::Caption)
                                        .muted(true),
                                )
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("ibx-form-open-{}", form.id)),
                                        "Open Session →",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.select_session(sid.clone(), window, cx);
                                    })),
                                ),
                        )
                        .child(self.render_rich_form_card(a, form, cx)),
                );
            }
        }

        if let Some(ref wrk_att) = self.workers_attention_items {
            let items = wrk_att
                .get("data")
                .unwrap_or(wrk_att)
                .as_array()
                .or_else(|| wrk_att.get("items").and_then(Value::as_array));
            if let Some(arr) = items
                && !arr.is_empty()
            {
                root = root.child(Eyebrow::new(
                    a,
                    format!("Distributed Worker Batch Approvals ({})", arr.len()),
                ));
                for (wi, item) in arr.iter().take(20).enumerate() {
                    let wid = item
                        .get("id")
                        .or_else(|| item.get("requestID"))
                        .and_then(Value::as_str)
                        .unwrap_or("worker-req")
                        .to_owned();
                    let label = item
                        .get("message")
                        .or_else(|| item.get("title"))
                        .or_else(|| item.get("action"))
                        .and_then(Value::as_str)
                        .map(sanitize_text)
                        .unwrap_or_else(|| wid.clone());
                    let id_ok = wid.clone();
                    let id_no = wid.clone();
                    root = root.child(
                        Card::new(a).padding(CardPadding::Sm).child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(s.gap_sm())
                                .child(Text::new(a, label).role(TextRole::Caption).medium(true))
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(4.))
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("wrk-att-ok-{wi}")),
                                                "Approve",
                                            )
                                            .variant(ButtonVariant::Primary)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.answer_worker_attention_action(
                                                    serde_json::json!({
                                                        "id": id_ok,
                                                        "decision": "approve",
                                                    }),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        )
                                        .child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("wrk-att-no-{wi}")),
                                                "Deny",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.answer_worker_attention_action(
                                                    serde_json::json!({
                                                        "id": id_no,
                                                        "decision": "reject",
                                                    }),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        ),
                                ),
                        ),
                    );
                }
            }
        }

        root.into_any_element()
    }

    // ---------- 5. harness (Claude / Codex / ACP providers + runs control) ----------
    fn render_agents_harness(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "External Agents · Antigravity, Claude, Codex and ACP")
                    .eyebrow("EXECUTION")
                    .description(
                        "Probe providers, verify authentication, and control active harness runs.",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-harness",
                        RcIcon::Refresh,
                        "Refresh harnesses",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Harness, window, cx);
                        }),
                    )),
            )
            .child(self.render_harness_launch_card(a, cx));

        let Some(snap) = self.harnesses.as_ref() else {
            return root
                .child(
                    EmptyState::new(a, "hub-harness-empty", "Harness registry not loaded")
                        .description(
                            "Probe connected providers to inspect installed CLI agents and active runs.",
                        )
                        .action(
                            Button::new(a, "btn-refresh-harness-empty", "Load Harnesses")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.load_agents_view_data(AgentsView::Harness, window, cx);
                                })),
                        ),
                )
                .into_any_element();
        };

        for (idx, prov) in snap.providers.iter().enumerate() {
            let pid = prov
                .id
                .clone()
                .unwrap_or_else(|| harness_driver_label(prov.driver).to_lowercase());
            let title = sanitize_text(prov.label.as_deref().unwrap_or(&prov.executable));
            let detail_line = format!(
                "{} · {} · {}",
                harness_driver_label(prov.driver),
                sanitize_text(&prov.executable),
                sanitize_text(prov.version.as_deref().unwrap_or("unprobed"))
            );
            let auth_pill = prov.authenticated.map(|auth| {
                if auth {
                    ("Authenticated", Tone::Success)
                } else {
                    ("Auth required", Tone::Warning)
                }
            });

            let driver_str = prov.driver.as_str().to_owned();
            let can_install = !prov.installed && prov.driver != redcode_client::HarnessDriver::Acp;
            let can_login = prov.installed
                && prov.authenticated != Some(true)
                && !matches!(
                    prov.driver,
                    redcode_client::HarnessDriver::Acp | redcode_client::HarnessDriver::Claude
                );

            let mut card = Card::new(a).child(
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
                                .flex_col()
                                .child(Text::new(a, title).role(TextRole::Body).medium(true))
                                .child(
                                    Text::new(a, detail_line)
                                        .role(TextRole::Caption)
                                        .muted(true),
                                )
                                .when_some(prov.detail.as_deref(), |col, note| {
                                    col.child(
                                        Text::new(a, truncate_chars(&sanitize_text(note), 96))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .when_some(auth_pill, |row, (label, tone)| {
                                    row.child(Pill::new(a, label).tone(tone))
                                })
                                .child(
                                    StatusIndicator::new(
                                        a,
                                        if prov.installed {
                                            "Installed"
                                        } else {
                                            "Missing"
                                        },
                                    )
                                    .tone(if prov.installed {
                                        Tone::Success
                                    } else {
                                        Tone::Warning
                                    }),
                                )
                                .child({
                                    let pid_probe = pid.clone();
                                    Button::new(
                                        a,
                                        SharedString::from(format!("btn-probe-h-{idx}")),
                                        "Probe",
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.probe_harness_provider(pid_probe.clone(), window, cx);
                                    }))
                                })
                                .when(can_install, |row| {
                                    let drv_inst = driver_str.clone();
                                    row.child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("btn-inst-h-{idx}")),
                                            "Install",
                                        )
                                        .variant(ButtonVariant::Primary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.install_or_login_harness(
                                                drv_inst.clone(),
                                                true,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                })
                                .when(can_login, |row| {
                                    let pid_login = pid.clone();
                                    row.child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("btn-login-h-{idx}")),
                                            "Login",
                                        )
                                        .variant(ButtonVariant::Primary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.install_or_login_harness(
                                                pid_login.clone(),
                                                false,
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                }),
                        ),
                );
            if !prov.limits.is_empty() {
                let mut limits_col = div().flex().flex_col().gap(s.gap_sm());
                for (lidx, lim) in prov.limits.iter().enumerate() {
                    let label = match lim.window.as_str() {
                        "five_hour" => "5-hour quota".to_owned(),
                        "seven_day" => "Weekly quota".to_owned(),
                        _ => lim.model.clone().unwrap_or_else(|| lim.window.clone()),
                    };
                    let tone = if lim.used >= 90.0 {
                        Tone::Danger
                    } else if lim.used >= 70.0 {
                        Tone::Warning
                    } else {
                        Tone::Info
                    };
                    limits_col = limits_col.child(
                        Meter::new(
                            a,
                            SharedString::from(format!("hrn-lim-{idx}-{lidx}")),
                            label,
                            lim.used.clamp(0.0, 100.0),
                        )
                        .tone(tone),
                    );
                }
                card = card.child(limits_col);
            }
            root = root.child(card);
        }

        if !snap.runs.is_empty() {
            root = root.child(Eyebrow::new(a, "Active Harness Runs"));
            for (idx, run) in snap.runs.iter().enumerate() {
                let rid = run.id.clone();
                let run_cmd = format!(
                    "{} {}",
                    harness_driver_label(run.driver),
                    directory_basename(&run.directory)
                );
                let job_label = monitor_label(MonitorDescriptor {
                    id: &run.id,
                    command: &run_cmd,
                });
                let state_tone = match run.state.as_str() {
                    "running" | "active" => Tone::Success,
                    "failed" | "error" => Tone::Danger,
                    "queued" | "waiting" => Tone::Warning,
                    _ => Tone::Info,
                };
                root = root.child(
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
                                    .flex_col()
                                    .child(
                                        Text::new(a, job_label)
                                            .role(TextRole::Body)
                                            .medium(true),
                                    )
                                    .when_some(run.model.as_deref(), |col, model| {
                                        col.child(
                                            Text::new(a, format!("Model: {}", sanitize_text(model)))
                                                .role(TextRole::Caption)
                                                .muted(true),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(Pill::new(a, run.state.clone()).tone(state_tone))
                                    .when(run.queued > 0, |row| {
                                        row.child(
                                            Pill::new(a, format!("{} queued", run.queued))
                                                .tone(Tone::Warning),
                                        )
                                    })
                                    .child({
                                        let rid_insp = rid.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("btn-insp-hrun-{idx}")),
                                            "Inspect",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.inspect_harness_run_action(
                                                rid_insp.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child({
                                        let rid_rec = rid.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("btn-rec-hrun-{idx}")),
                                            "Reconcile",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.close_or_reconcile_harness_run(
                                                rid_rec.clone(),
                                                true,
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child({
                                        let rid_int = rid.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("btn-int-hrun-{idx}")),
                                            "Interrupt",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.interrupt_harness_run_action(
                                                rid_int.clone(),
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("btn-cls-hrun-{idx}")),
                                            "Close",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.close_or_reconcile_harness_run(
                                                rid.clone(),
                                                false,
                                                window,
                                                cx,
                                            );
                                        })),
                                    ),
                            ),
                    ),
                );
            }
        }

        if let Some((ref run_id, ref val)) = self.harness_inspected_run {
            let rid_send = run_id.clone();
            let rid_steer = run_id.clone();
            let rid_refresh = run_id.clone();
            let state = val["run"]["state"].as_str().unwrap_or("unknown");
            let busy = matches!(state, "running" | "waiting");
            let mut actions = div().flex().flex_wrap().items_center().gap(s.gap_sm())
                .child(Text::new(a, format!("{} · {} queued", state, val["run"]["queued"].as_u64().unwrap_or_default())))
                .child(Button::new(a, "run-refresh", "Refresh").size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, w, cx| app.inspect_harness_run_action(rid_refresh.clone(), w, cx))));
            if matches!(state, "interrupted" | "failed") && val["run"]["nativeID"].is_string()
                && val["run"]["capabilities"]["resume"] == true {
                let rid = run_id.clone();
                actions = actions.child(Button::new(a, "run-resume", "Resume").size(ControlSize::Sm)
                    .on_click(cx.listener(move |app, _, w, cx| app.respond_harness_action(rid.clone(), None, w, cx))));
            }
            let mut requests = div().flex().flex_col().gap(s.gap_sm());
            let mut tasks = div().flex().flex_col().gap(s.gap_sm());
            let agents = val["tasks"].as_array().into_iter().flatten().filter(|t| t["kind"] == "agent");
            for (idx, task) in agents.enumerate() {
                if idx == 0 { tasks = tasks.child(Eyebrow::new(a, "Subagents")); }
                let status = task["status"].as_str().unwrap_or("unknown");
                let title = sanitize_text(task["title"].as_str().unwrap_or("Agent"));
                tasks = tasks.child(Text::new(a, format!("{title} · {status}")));
                if let Some(output) = task["output"].as_str().filter(|s| !s.is_empty()) {
                    tasks = tasks.child(Text::new(a, truncate_chars(&sanitize_text(output), 400)).role(TextRole::Caption));
                }
            }
            if let Some(detail) = val["run"]["detail"].as_str() {
                tasks = tasks.child(Text::new(a, sanitize_text(detail)).role(TextRole::Caption));
            }
            if let Some(events) = val["events"].as_array() {
                for event in events.iter().rev().filter(|v| matches!(v["kind"].as_str(), Some("input" | "text" | "error"))).take(6).collect::<Vec<_>>().into_iter().rev() {
                    let kind = event["kind"].as_str().unwrap_or_default();
                    let text = sanitize_text(event["text"].as_str().unwrap_or_default());
                    tasks = tasks.child(Text::new(a, format!("{kind} · {}", truncate_chars(&text, 1200))));
                }
            }
            for (index, request) in val["requests"].as_array().into_iter().flatten().enumerate() {
                let Some(id) = request["id"].as_str() else { continue; };
                let mut row = div().flex().flex_wrap().gap(s.gap_sm());
                let mut choices = vec![("Decline".to_owned(), serde_json::json!({"request":id,"allow":false,"answers":{}}))];
                requests = requests.child(Text::new(a, sanitize_text(request["title"].as_str().unwrap_or("Request"))))
                    .child(Text::new(a, sanitize_text(request["detail"].as_str().unwrap_or(""))).role(TextRole::Caption));
                match request["kind"].as_str() {
                    Some("permission" | "plan") => choices.push(("Allow once".into(), serde_json::json!({"request":id,"allow":true,"answers":{}}))),
                    Some("question") => {
                        let questions = request["questions"].as_array().map(Vec::as_slice).unwrap_or_default();
                        if let [q] = questions && let Some(key) = q["id"].as_str() {
                            requests = requests.child(Text::new(a, sanitize_text(q["text"].as_str().unwrap_or(""))));
                            for opt in q["options"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                                choices.push((opt.into(), serde_json::json!({"request":id,"allow":true,"answers":{(key):opt}})));
                            }
                        }
                        if choices.len() == 1 {
                            requests = requests.child(Text::new(a, "Open the web client to answer this form."));
                        }
                    }
                    _ => {}
                }
                for (i, (label, payload)) in choices.into_iter().enumerate() {
                    let rid = run_id.clone();
                    row = row.child(Button::new(a, SharedString::from(format!("hrun-choice-{index}-{i}")), label)
                        .size(ControlSize::Sm).on_click(cx.listener(move |app, _, w, cx| {
                            app.respond_harness_action(rid.clone(), Some(payload.clone()), w, cx);
                        })));
                }
                requests = requests.child(row);
            }
            root = root.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Eyebrow::new(a, format!("Run Inspector · {run_id}")))
                            .child(
                                Button::new(a, "btn-close-hrun-insp", "Dismiss")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.harness_control.revision += 1;
                                        app.harness_inspected_run = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(actions)
                    .child(tasks)
                    .child(requests)
                    .when(busy || state == "ready", |card| card.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                "hrun-followup-input",
                                &self.harness_followup_input,
                                "Follow-up prompt",
                            )))
                            .child(
                                Button::new(a, "btn-hrun-followup-send", if busy { "Queue" } else { "Send" })
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.prompt_harness_run_action(
                                            rid_send.clone(), false,
                                            window,
                                            cx,
                                        );
                                    })),
                            ).when(crate::harness_control::can_steer(val), |row| row.child(
                                Button::new(a, "hrun-steer", "Steer").size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, w, cx| {
                                        app.prompt_harness_run_action(rid_steer.clone(), true, w, cx);
                                    })),
                            )),
                    ))
                    .child(
                        CodeBlock::new(a, "hrun-insp-json", sanitize_json_pretty(val, 4000))
                            .language("json"),
                    ),
            );
        }
        root.into_any_element()
    }

    // ---------- 6. usage (Period Filter + BreakdownBar + Activity & Cost BarCharts + Sparklines) ----------
    fn render_agents_usage(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let total_cost: f64 = self.sessions.iter().filter_map(|ses| ses.cost).sum();
        let input_tokens: f64 = self
            .sessions
            .iter()
            .filter_map(|ses| ses.tokens.as_ref().map(|t| t.input))
            .sum();
        let output_only_tokens: f64 = self
            .sessions
            .iter()
            .filter_map(|ses| ses.tokens.as_ref().map(|t| t.output))
            .sum();
        let reasoning_tokens: f64 = self
            .sessions
            .iter()
            .filter_map(|ses| ses.tokens.as_ref().map(|t| t.reasoning))
            .sum();
        let cache_read_tokens: f64 = self
            .sessions
            .iter()
            .filter_map(|ses| ses.tokens.as_ref().map(|t| t.cache.read))
            .sum();
        let cache_write_tokens: f64 = self
            .sessions
            .iter()
            .filter_map(|ses| ses.tokens.as_ref().map(|t| t.cache.write))
            .sum();
        let total_tokens = input_tokens
            + output_only_tokens
            + reasoning_tokens
            + cache_read_tokens
            + cache_write_tokens;
        let output_tokens = output_only_tokens + reasoning_tokens;

        let stats_root = self
            .session_stats
            .as_ref()
            .map(|v| v.get("data").unwrap_or(v));
        let daily_steps_bars: Vec<BarCategory> = stats_root
            .and_then(|v| v.get("activity").and_then(Value::as_array))
            .map(|arr| {
                arr.iter()
                    .filter_map(|pt| {
                        let date = pt.get("date").and_then(Value::as_str)?;
                        let lbl = if date.len() >= 10 { &date[5..10] } else { date };
                        let steps = pt.get("steps").and_then(Value::as_f64).unwrap_or(0.0);
                        Some(BarCategory::new(lbl.to_owned(), steps))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let daily_cost_spark: Vec<f64> = stats_root
            .and_then(|v| v.get("activity").and_then(Value::as_array))
            .map(|arr| {
                arr.iter()
                    .map(|pt| {
                        pt.get("cost")
                            .or_else(|| pt.get("steps"))
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0)
                    })
                    .collect()
            })
            .unwrap_or_default();

        let categories: Vec<BarCategory> = self
            .sessions
            .iter()
            .filter(|ses| ses.cost.unwrap_or(0.0) > 0.0)
            .take(8)
            .map(|ses| {
                BarCategory::new(
                    truncate_chars(&sanitize_text(&session_display_title(ses)), 12),
                    ses.cost.unwrap_or(0.0),
                )
            })
            .collect();

        let token_mix_items = vec![
            BreakdownItem::new("tok-in", "Input", input_tokens).series(SeriesRole::One),
            BreakdownItem::new("tok-out", "Output", output_only_tokens).series(SeriesRole::Two),
            BreakdownItem::new("tok-reas", "Reasoning", reasoning_tokens).series(SeriesRole::Three),
            BreakdownItem::new("tok-cr", "Cache Read", cache_read_tokens).series(SeriesRole::Four),
            BreakdownItem::new("tok-cw", "Cache Write", cache_write_tokens).series(SeriesRole::Five),
        ];

        let mut cost_kpi = KpiCard::new(a, "kpi-cost", "Session Spend", format!("${total_cost:.2}"));
        if daily_cost_spark.len() > 1 {
            cost_kpi = cost_kpi.sparkline(
                Sparkline::new(
                    a,
                    "usage-cost-spark",
                    "Daily activity trend",
                    daily_cost_spark.iter().copied(),
                )
                .variant(SparklineVariant::Area)
                .series(SeriesRole::One),
            );
        }

        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Usage & Cost Analytics")
                    .eyebrow("EXECUTION")
                    .description("Real-time session spend, token mix, daily steps, and daemon statistics.")
                    .action({
                        let period_label = match self.home_period {
                            "last_7d" => "Last 7d",
                            "last_30d" => "Last 30d",
                            _ => "All time",
                        };
                        let weak_usage = cx.entity().downgrade();
                        crate::settings::settings_select(
                            a,
                            "usage-period-toggle",
                            period_label,
                            vec![
                                ("last_7d".into(), "Last 7d".into()),
                                ("last_30d".into(), "Last 30d".into()),
                                ("all".into(), "All time".into()),
                            ],
                            move |val, window, cx| {
                                let _ = weak_usage.update(cx, |app, cx| {
                                    let next: &'static str = match val.as_str() {
                                        "last_7d" => "last_7d",
                                        "last_30d" => "last_30d",
                                        _ => "all",
                                    };
                                    app.set_home_period(next, window, cx);
                                });
                            },
                        )
                    })
                    .action(icon_button(
                        a,
                        "btn-refresh-usage",
                        RcIcon::Refresh,
                        "Refresh server stats",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_home_data(window, cx);
                        }),
                    )),
            )
            .child(
                MetricStrip::new(a, "usage-metrics", "Usage summary")
                    .child(cost_kpi)
                    .child(KpiCard::new(
                        a,
                        "kpi-toks",
                        "Tracked Tokens",
                        format!("{:.1}k", total_tokens / 1000.0),
                    ))
                    .child(KpiCard::new(
                        a,
                        "kpi-cnt",
                        "Sessions",
                        self.sessions.len().to_string(),
                    )),
            )
            .child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Token Mix & Efficiency"))
                    .when(total_tokens > 0.0, |card| {
                        if let Ok(bar) = BreakdownBar::new(
                            a,
                            "usage-token-mix-bar",
                            "Token mix breakdown",
                            token_mix_items,
                        ) {
                            card.child(bar)
                        } else {
                            card
                        }
                    })
                    .child({
                        let pct = ((cache_read_tokens / total_tokens.max(1.0)) * 100.0)
                            .clamp(0.0, 100.0);
                        let summary: SharedString = format!(
                            "{:.1}k / {:.1}k tokens ({pct:.0}%)",
                            cache_read_tokens / 1000.0,
                            total_tokens / 1000.0
                        )
                        .into();
                        Meter::new(a, "usage-cache-meter", "Prompt Cache Reuse", pct)
                            .tone(Tone::Success)
                            .format_value(move |_| summary.clone())
                    })
                    .child({
                        let pct = ((output_tokens / total_tokens.max(1.0)) * 100.0)
                            .clamp(0.0, 100.0);
                        let summary: SharedString = format!(
                            "{:.1}k / {:.1}k tokens ({pct:.0}%)",
                            output_tokens / 1000.0,
                            total_tokens / 1000.0
                        )
                        .into();
                        Meter::new(a, "usage-output-meter", "Output & Reasoning Share", pct)
                            .tone(Tone::Info)
                            .format_value(move |_| summary.clone())
                    }),
            );

        if !daily_steps_bars.is_empty() {
            root = root.child(
                Card::new(a).child(
                    BarChart::new(
                        a,
                        "usage-daily-steps-chart",
                        "Daily Activity (Steps)",
                        daily_steps_bars,
                    )
                    .size(ChartSize::Small)
                    .series(SeriesRole::Two),
                ),
            );
        }

        if !categories.is_empty() {
            root = root.child(Card::new(a).child(BarChart::new(
                a,
                "usage-cost-chart",
                "Cost by Recent Session (USD)",
                categories,
            )));
        }

        if let Some(ref stats) = self.session_stats {
            root = root
                .child(Eyebrow::new(a, "Server Usage Stats (/experimental/session/stats)"))
                .child(
                    CodeBlock::new(a, "usage-stats-json", sanitize_json_pretty(stats, 4000))
                        .language("json"),
                );
        }

        root.into_any_element()
    }

    // ---------- 7. project-environments ----------
    fn render_agents_project_envs(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Project Environments")
                    .eyebrow("WORKSPACES")
                    .description(
                        "Per-project setup recipes and redacted environment variable snapshots.",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-penv",
                        RcIcon::Refresh,
                        "Refresh project environments",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(
                                AgentsView::ProjectEnvironments,
                                window,
                                cx,
                            );
                        }),
                    )),
            );

        if let Some(ref envs) = self.project_envs {
            let recipes = envs
                .get("data")
                .unwrap_or(envs)
                .get("recipes")
                .or_else(|| envs.get("recipes"))
                .or_else(|| envs.get("data"))
                .and_then(Value::as_array);
            if let Some(arr) = recipes
                && !arr.is_empty()
            {
                for (ri, item) in arr.iter().take(24).enumerate() {
                    let rid = item
                        .get("id")
                        .or_else(|| item.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or("recipe")
                        .to_owned();
                    let label = item
                        .get("name")
                        .or_else(|| item.get("title"))
                        .and_then(Value::as_str)
                        .map(sanitize_text)
                        .unwrap_or_else(|| rid.clone());
                    let cmd = item
                        .get("command")
                        .or_else(|| item.get("script"))
                        .and_then(Value::as_str)
                        .map(sanitize_text);
                    let rid_run = rid.clone();
                    root = root.child(
                        Card::new(a).padding(CardPadding::Sm).child(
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
                                        .flex_col()
                                        .child(
                                            Text::new(a, label)
                                                .role(TextRole::Body)
                                                .medium(true),
                                        )
                                        .when_some(cmd, |c, sc| {
                                            c.child(
                                                Text::new(a, truncate_chars(&sc, 72))
                                                    .role(TextRole::Code)
                                                    .muted(true),
                                            )
                                        }),
                                )
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("penv-run-{ri}")),
                                        "Run Recipe",
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.run_project_env_action(rid_run.clone(), window, cx);
                                    })),
                                ),
                        ),
                    );
                }
            }
            root = root.child(
                CodeBlock::new(a, "proj-envs-json", sanitize_json_pretty(envs, 5000))
                    .language("json"),
            );
        } else {
            root = root.child(
                EmptyState::new(a, "penv-empty", "Project environments not loaded")
                    .description("Click Refresh to inspect project environment recipes (secrets automatically redacted).")
                    .action(
                        Button::new(a, "btn-refresh-penv-empty", "Load Project Environments")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_agents_view_data(
                                    AgentsView::ProjectEnvironments,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            );
        }
        root.into_any_element()
    }

    // ---------- 8. environments (Worker environments) ----------
    fn render_agents_worker_envs(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Worker Execution Environments")
                    .eyebrow("WORKSPACES")
                    .description(
                        "Container and host environments registered for remote offload (secrets redacted).",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-wenv",
                        RcIcon::Refresh,
                        "Refresh worker environments",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Environments, window, cx);
                        }),
                    )),
            );

        if let Some(ref envs) = self.worker_envs {
            root = root.child(
                CodeBlock::new(a, "worker-envs-json", sanitize_json_pretty(envs, 5000))
                    .language("json"),
            );
        } else {
            root = root.child(
                EmptyState::new(a, "wenv-empty", "Worker environments not loaded")
                    .description("Click Refresh to inspect registered worker execution environments.")
                    .action(
                        Button::new(a, "btn-refresh-wenv-empty", "Load Worker Environments")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_agents_view_data(AgentsView::Environments, window, cx);
                            })),
                    ),
            );
        }
        root.into_any_element()
    }

    // ---------- 9. worktrees ----------
    fn render_agents_worktrees(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Git Worktrees")
                    .eyebrow("WORKSPACES")
                    .description("Create and switch isolated Git worktrees for parallel agents.")
                    .action(icon_button(
                        a,
                        "btn-refresh-wt",
                        RcIcon::Refresh,
                        "Refresh worktrees",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Worktrees, window, cx);
                        }),
                    )),
            )
            .child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(div().flex_1().min_w_0().child(a.field(
                                "wt-name-input",
                                &self.worktree_name_input,
                                "Worktree branch name",
                            )))
                            .child(
                                Button::new(a, "btn-create-wt", "+ Create Worktree")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.create_worktree_from_input(window, cx);
                                    })),
                            ),
                    )
                    .child(a.field(
                        "wt-checkpoint-msg",
                        &self.worktree_checkpoint_msg,
                        "Checkpoint commit message",
                    )),
            );

        if self.worktrees.is_empty() {
            root = root.child(
                EmptyState::new(a, "wt-empty", "No worktrees listed yet")
                    .description("Create an isolated worktree above to run agents in parallel."),
            );
        } else {
            for (idx, wt) in self.worktrees.iter().enumerate() {
                let path = wt.path.clone();
                let safe_path = sanitize_text(&wt.path);
                let branch = wt
                    .branch
                    .as_deref()
                    .map(sanitize_text)
                    .unwrap_or_else(|| sanitize_text(&directory_basename(&wt.path)));
                root = root.child(
                    Card::new(a).padding(CardPadding::Sm).child(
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
                                    .flex_col()
                                    .child(
                                        Text::new(a, branch)
                                            .role(TextRole::Body)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(a, safe_path)
                                            .role(TextRole::Code)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .when(wt.primary == Some(true), |row| {
                                        row.child(Pill::new(a, "Primary").tone(Tone::Info))
                                    })
                                    .when_some(wt.dirty, |row, dirty| {
                                        row.child(
                                            Pill::new(a, if dirty { "Dirty" } else { "Clean" })
                                                .tone(if dirty {
                                                    Tone::Warning
                                                } else {
                                                    Tone::Success
                                                }),
                                        )
                                    })
                                    .child({
                                        let p_insp = path.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("wt-insp-{idx}")),
                                            "Inspect",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.worktree_lifecycle_action(
                                                p_insp.clone(),
                                                "inspect",
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child({
                                        let p_cp = path.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("wt-cp-{idx}")),
                                            "Checkpoint",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.worktree_lifecycle_action(
                                                p_cp.clone(),
                                                "checkpoint",
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .child({
                                        let p_int = path.clone();
                                        Button::new(
                                            a,
                                            SharedString::from(format!("wt-int-{idx}")),
                                            "Integrate",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.worktree_lifecycle_action(
                                                p_int.clone(),
                                                "integrate",
                                                window,
                                                cx,
                                            );
                                        }))
                                    })
                                    .when(wt.primary != Some(true), |row| {
                                        let p_arch = path.clone();
                                        let p_rm = path.clone();
                                        row.child(
                                            Button::new(
                                                a,
                                                SharedString::from(format!("wt-arch-{idx}")),
                                                "Archive",
                                            )
                                            .variant(ButtonVariant::Ghost)
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(move |app, _, window, cx| {
                                                app.worktree_lifecycle_action(
                                                    p_arch.clone(),
                                                    "archive",
                                                    window,
                                                    cx,
                                                );
                                            })),
                                        )
                                        .child(icon_button(
                                            a,
                                            SharedString::from(format!("wt-rm-{idx}")),
                                            RcIcon::Trash,
                                            "Remove worktree",
                                            false,
                                            false,
                                            cx.listener(move |app, _, window, cx| {
                                                app.remove_worktree_action(
                                                    p_rm.clone(),
                                                    window,
                                                    cx,
                                                );
                                            }),
                                        ))
                                    })
                                    .child(icon_button(
                                        a,
                                        SharedString::from(format!("wt-open-{idx}")),
                                        RcIcon::ArrowRight,
                                        "Open new session in worktree",
                                        false,
                                        false,
                                        cx.listener(move |app, _, window, cx| {
                                            app.create_session_in(
                                                Some(path.clone()),
                                                None,
                                                window,
                                                cx,
                                            );
                                        }),
                                    )),
                            ),
                    ),
                );
            }
        }
        if let Some((ref wt_path, ref val)) = self.worktree_inspect_result {
            root = root.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(Eyebrow::new(
                                a,
                                format!("Worktree Inspection · {}", directory_basename(wt_path)),
                            ))
                            .child(
                                Button::new(a, "wt-insp-dismiss", "Close")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, _, cx| {
                                        app.worktree_inspect_result = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        CodeBlock::new(a, "wt-insp-json", sanitize_json_pretty(val, 4000))
                            .language("json"),
                    ),
            );
        }
        root.into_any_element()
    }

    // ---------- 10. servers (Workers, K8s Reverse-Tunnel Invitations & Batches) ----------
    fn render_agents_servers(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let online = self.workers.as_ref().map_or(0, online_worker_count);
        let tunnels = self.workers.as_ref().map_or(0, tunnel_worker_count);
        let batches = self.workers.as_ref().map_or(0, |w| w.batches.len());

        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Workers Pool & K8s Reverse Tunnels")
                    .eyebrow("INFRASTRUCTURE")
                    .description(
                        "Offload builds, tests, and reviews across local slots and Raspberry Pi / K8s nodes.",
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-servers",
                        RcIcon::Refresh,
                        "Refresh workers",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Servers, window, cx);
                        }),
                    )),
            )
            .child(
                MetricStrip::new(a, "workers-metrics", "Worker pool")
                    .child(KpiCard::new(a, "kpi-w-on", "Online", online.to_string()))
                    .child(KpiCard::new(
                        a,
                        "kpi-w-tun",
                        "Reverse Tunnels",
                        tunnels.to_string(),
                    ))
                    .child(KpiCard::new(a, "kpi-w-bat", "Batches", batches.to_string())),
            )
            .child(
                Card::new(a)
                    .child(Heading::new(a, "Create Standalone Tunnel Invite (K8s / NAT)").level(4))
                    .child(a.field("hub-inv-id", &self.invite_id_input, "Worker ID"))
                    .child(a.field("hub-inv-tags", &self.invite_tags_input, "Tags"))
                    .child(
                        Button::new(a, "hub-btn-inv", "Generate Tunnel Command")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.generate_worker_invite(window, cx);
                            })),
                    ),
            );

        if let Some(ref inv) = self.latest_invite {
            let cmd = build_tunnel_connect_command(&self.client.endpoint().url, inv);
            let copy_cmd = cmd.clone();
            let redacted_preview = sanitize_text(&cmd);
            let expiry_pill = format_remaining_until(inv.expires_at)
                .map(|rem| format!("Expires in {rem}"))
                .unwrap_or_else(|| "Expired".into());

            root = root.child(
                Card::new(a)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(Eyebrow::new(a, "Ready-to-run Worker Command (Redacted Preview)"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(Pill::new(a, expiry_pill).tone(Tone::Info))
                                    .child(icon_button(
                                        a,
                                        "hub-copy-inv",
                                        RcIcon::Copy,
                                        "Copy worker command",
                                        false,
                                        false,
                                        cx.listener(move |app, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_cmd.clone(),
                                            ));
                                            app.status_banner =
                                                Some("Worker command copied.".into());
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .child(CodeBlock::new(a, "hub-tunnel-cmd", redacted_preview).language("shell")),
            );
        }

        if let Some(snap) = self.workers.as_ref() {
            if snap.workers.is_empty() && snap.batches.is_empty() {
                root = root.child(
                    EmptyState::new(a, "workers-empty", "No workers connected")
                        .description("Generate a tunnel invite above to attach a remote worker."),
                );
            }
            for (w_idx, w) in snap.workers.iter().enumerate() {
                let raw_wid = w.worker.id().to_owned();
                let wid_probe = raw_wid.clone();
                let wid_rm = raw_wid.clone();
                let wid = sanitize_text(&raw_wid);
                let address = sanitize_text(&w.worker.display_address());
                root = root.child(
                    Card::new(a).padding(CardPadding::Sm).child(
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
                                    .flex_col()
                                    .child(Text::new(a, wid).role(TextRole::Body).medium(true))
                                    .child(Text::new(a, address).role(TextRole::Code).muted(true)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .when_some(w.platform.clone(), |row, plat| {
                                        row.child(Pill::new(a, plat).tone(Tone::Neutral))
                                    })
                                    .when_some(w.latency_ms, |row, ms| {
                                        row.child(
                                            Pill::new(a, format!("{ms:.0} ms")).tone(Tone::Info),
                                        )
                                    })
                                    .child(
                                        StatusIndicator::new(a, w.connection.clone()).tone(
                                            if w.connection == "online" {
                                                Tone::Success
                                            } else {
                                                Tone::Warning
                                            },
                                        ),
                                    )
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("wrk-probe-{w_idx}")),
                                            "Probe",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.probe_worker_action(
                                                wid_probe.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                    .child(icon_button(
                                        a,
                                        SharedString::from(format!("wrk-rm-{w_idx}")),
                                        RcIcon::Trash,
                                        "Remove worker",
                                        false,
                                        false,
                                        cx.listener(move |app, _, window, cx| {
                                            app.remove_worker_action(wid_rm.clone(), window, cx);
                                        }),
                                    )),
                            ),
                    ),
                );
            }
            if !snap.batches.is_empty() {
                root = root.child(Eyebrow::new(a, "Worker Batches"));
                for b in &snap.batches {
                    let safe_error = b
                        .error
                        .as_deref()
                        .map(sanitize_text)
                        .unwrap_or_else(|| "None".into());
                    root = root.child(
                        PropertyPanel::new(a)
                            .title(b.id.clone())
                            .property("Created", b.created_at.clone())
                            .property("Observing", b.observing.to_string())
                            .property("Error", safe_error),
                    );
                }
            }
        } else {
            root = root.child(
                EmptyState::new(a, "workers-empty", "Worker pool not loaded")
                    .description("Click Refresh to inspect registered local and tunnel workers."),
            );
        }
        root.into_any_element()
    }

    // ---------- 11. hosts (CPU / RAM host resources) ----------
    fn render_agents_hosts(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Host Resources (CPU & RAM)")
                    .eyebrow("INFRASTRUCTURE")
                    .description("Live host resource utilization from GET /api/resources.")
                    .action(icon_button(
                        a,
                        "btn-refresh-hosts",
                        RcIcon::Refresh,
                        "Refresh host resources",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Hosts, window, cx);
                        }),
                    )),
            );

        if let Some(ref res) = self.host_resources {
            let (cpu_pct, host_used, host_total) = crate::app_actions::parse_host_resources(res);
            let mem_pct = match (host_used, host_total) {
                (Some(u), Some(t)) if t > 0.0 => Some((u / t) * 100.0),
                _ => extract_percent_metric(
                    res,
                    &[&["memoryPercent"], &["memory", "percent"]],
                ),
            };
            let mut gauges = div().flex().flex_wrap().items_center().gap(s.gap_lg());
            if let Some(cpu) = cpu_pct {
                gauges = gauges.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(
                            RadialProgress::new(a, "hosts-cpu-ring", "Host CPU", Some(cpu as f32))
                                .tone(if cpu > 80.0 {
                                    Tone::Warning
                                } else {
                                    Tone::Success
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(Text::new(a, "Host CPU").role(TextRole::Body).medium(true))
                                .child(
                                    Text::new(a, format!("{cpu:.1}% utilization"))
                                        .role(TextRole::Caption)
                                        .muted(true),
                                ),
                        ),
                );
            }
            if let Some(mem) = mem_pct {
                gauges = gauges.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s.gap_sm())
                        .child(
                            RadialProgress::new(a, "hosts-ram-ring", "Host RAM", Some(mem as f32))
                                .tone(if mem > 85.0 { Tone::Warning } else { Tone::Info }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(Text::new(a, "Host RAM").role(TextRole::Body).medium(true))
                                .child(
                                    Text::new(
                                        a,
                                        match (host_used, host_total) {
                                            (Some(u), Some(t)) => format!(
                                                "{} / {}",
                                                format_bytes(u as u64),
                                                format_bytes(t as u64)
                                            ),
                                            _ => format!("{mem:.1}%"),
                                        },
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                ),
                        ),
                );
            }

            let mut hist_chart = CompositeChart::new(a)
                .title("Live Host & Server Resources (5s stream)")
                .series("Host RAM (GiB)", Tone::Info)
                .series("Server RSS (GiB)", Tone::Success)
                .series("CPU (%)", Tone::Warning)
                .child(gauges);
            if self.resource_history.len() > 1 {
                let host_pts: Vec<TimeSeriesPoint> = self
                    .resource_history
                    .iter()
                    .map(|pt| TimeSeriesPoint::new(pt.ts_ms, pt.host_mem_gib))
                    .collect();
                let srv_pts: Vec<TimeSeriesPoint> = self
                    .resource_history
                    .iter()
                    .map(|pt| TimeSeriesPoint::new(pt.ts_ms, pt.server_mem_gib))
                    .collect();
                let cpu_pts: Vec<TimeSeriesPoint> = self
                    .resource_history
                    .iter()
                    .map(|pt| TimeSeriesPoint::new(pt.ts_ms, pt.cpu_pct))
                    .collect();
                hist_chart = hist_chart.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .gap(s.gap_md())
                        .child(
                            div().flex_1().min_w(px(260.)).child(
                                TimeSeries::new(
                                    a,
                                    "hosts-mem-ts",
                                    "Memory (GiB)",
                                    [
                                        TimeSeriesDataset::new("Host RAM", host_pts)
                                            .series(SeriesRole::One),
                                        TimeSeriesDataset::new("Server RSS", srv_pts)
                                            .series(SeriesRole::Two),
                                    ],
                                )
                                .size(ChartSize::Small)
                                .area(true),
                            ),
                        )
                        .child(
                            div().flex_1().min_w(px(260.)).child(
                                TimeSeries::new(
                                    a,
                                    "hosts-cpu-ts",
                                    "CPU (%)",
                                    [TimeSeriesDataset::new("CPU %", cpu_pts)
                                        .series(SeriesRole::Three)],
                                )
                                .size(ChartSize::Small)
                                .area(true),
                            ),
                        ),
                );
            }
            root = root.child(hist_chart).child(
                CodeBlock::new(a, "host-res-json", sanitize_json_pretty(res, 4000))
                    .language("json"),
            );
        } else {
            root = root.child(
                EmptyState::new(a, "host-res-empty", "Host telemetry not loaded")
                    .description("Click Refresh Resources to inspect live host CPU and RAM usage.")
                    .action(
                        Button::new(a, "btn-refresh-hosts-empty", "Load Host Telemetry")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_agents_view_data(AgentsView::Hosts, window, cx);
                            })),
                    ),
            );
        }
        root.into_any_element()
    }

    // ---------- 12. memory (Diagnostics & Heap Captures) ----------
    fn render_agents_memory(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Memory Diagnostics & Captures")
                    .eyebrow("INFRASTRUCTURE")
                    .description(
                        "Inspect server heap telemetry and trigger redacted diagnostic captures.",
                    )
                    .action(
                        Button::new(a, "btn-start-memcap-samples", "Samples")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_memory_capture_kind("samples", window, cx);
                            })),
                    )
                    .action(
                        Button::new(a, "btn-start-memcap-cpu", "CPU Profile")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_memory_capture_kind("cpu", window, cx);
                            })),
                    )
                    .action(
                        Button::new(a, "btn-start-memcap", "Heap Snapshot")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_memory_capture_kind("heap", window, cx);
                            })),
                    )
                    .action(icon_button(
                        a,
                        "btn-refresh-mem",
                        RcIcon::Refresh,
                        "Refresh memory diagnostics",
                        false,
                        false,
                        cx.listener(|app, _, window, cx| {
                            app.load_agents_view_data(AgentsView::Memory, window, cx);
                        }),
                    )),
            );

        if self.memory_snapshot.is_none() && self.memory_captures.is_empty() {
            root = root.child(
                EmptyState::new(a, "mem-empty", "No memory diagnostics loaded")
                    .description(
                        "Trigger a heap capture or refresh to inspect live RedCode daemon memory.",
                    ),
            );
        }

        if let Some(ref mem) = self.memory_snapshot {
            root = root.child(
                CodeBlock::new(a, "mem-snap-json", sanitize_json_pretty(mem, 3000))
                    .language("json"),
            );
        }

        for (idx, cap) in self.memory_captures.iter().enumerate() {
            let mut details = Vec::new();
            if let Some(size) = cap.size_bytes {
                details.push(format_bytes(size));
            }
            if let Some(age) = format_elapsed_since(cap.created) {
                details.push(format!("{age} ago"));
            }
            let status_str = cap.status.clone().unwrap_or_else(|| "done".into());
            let tone = match status_str.as_str() {
                "done" | "completed" => Tone::Success,
                "running" | "capturing" => Tone::Info,
                "failed" | "error" => Tone::Danger,
                _ => Tone::Neutral,
            };

            let cap_id_cancel = cap.id.clone();
            let cap_id_del = cap.id.clone();
            let is_running_cap = matches!(status_str.as_str(), "running" | "capturing");

            root = root.child(
                Card::new(a).padding(CardPadding::Sm).child(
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
                                .flex_col()
                                .child(
                                    Text::new(a, sanitize_text(&cap.id))
                                        .role(TextRole::Code)
                                        .medium(true),
                                )
                                .when(!details.is_empty(), |col| {
                                    col.child(
                                        Text::new(a, details.join(" · "))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .when_some(cap.kind.clone(), |row, kind| {
                                    row.child(Pill::new(a, kind).tone(Tone::Neutral))
                                })
                                .child(
                                    Badge::new(
                                        a,
                                        SharedString::from(format!("mcap-{idx}")),
                                        status_str,
                                    )
                                    .tone(tone),
                                )
                                .when(is_running_cap, |row| {
                                    row.child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("mcap-stop-{idx}")),
                                            "Cancel",
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.cancel_memory_capture_action(
                                                cap_id_cancel.clone(),
                                                window,
                                                cx,
                                            );
                                        })),
                                    )
                                })
                                .child(icon_button(
                                    a,
                                    SharedString::from(format!("mcap-del-{idx}")),
                                    RcIcon::Trash,
                                    "Delete capture",
                                    false,
                                    false,
                                    cx.listener(move |app, _, window, cx| {
                                        app.delete_memory_capture_action(
                                            cap_id_del.clone(),
                                            window,
                                            cx,
                                        );
                                    }),
                                )),
                        ),
                ),
            );
        }
        root.into_any_element()
    }
}
