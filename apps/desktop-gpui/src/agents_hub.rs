//! M6 — Central `Agents` Hub covering all 12 views from `agents-menu-model.ts`
//! (Execution: sessions, tasks, automations, inbox, harness, usage;
//!  Workspaces: project-environments, environments, worktrees;
//!  Infrastructure: servers, hosts, memory).

use crate::app::RedcodeDesktop;
use crate::icons::RcIcon;
use crate::state::{
    AgentsView, build_tunnel_connect_command, directory_basename, harness_driver_label,
    online_worker_count, session_display_title, truncate_chars, tunnel_worker_count,
};
use redcode_client::PermissionReply;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::{PageHeading, PropertyPanel},
    base::{
        Badge, Button, ButtonVariant, Card, CodeBlock, EmptyState, Eyebrow, Heading,
        StatusIndicator, Text, Tone,
    },
    data::{BarCategory, BarChart, KpiCard, MetricStrip},
    gpui::{prelude::FluentBuilder as _, *},
};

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

impl RedcodeDesktop {
    pub fn render_agents_hub_page(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let p = a.palette();
        let s = a.spatial();

        let mut nav = div()
            .id("agents-hub-nav")
            .w(px(210.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(p.border.gpui())
            .bg(p.navigation.gpui())
            .p(s.inset_sm())
            .flex()
            .flex_col()
            .gap(px(4.));

        nav = nav.child(Eyebrow::new(a, "Execution"));
        for &v in &AgentsView::EXECUTION {
            nav = nav.child(self.render_agents_nav_btn(a, v, cx));
        }
        nav = nav.child(div().pt(s.gap_sm()).child(Eyebrow::new(a, "Workspaces")));
        for &v in &AgentsView::WORKSPACES {
            nav = nav.child(self.render_agents_nav_btn(a, v, cx));
        }
        nav = nav.child(div().pt(s.gap_sm()).child(Eyebrow::new(a, "Infrastructure")));
        for &v in &AgentsView::INFRASTRUCTURE {
            nav = nav.child(self.render_agents_nav_btn(a, v, cx));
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

    fn render_agents_nav_btn(
        &self,
        a: &Appearance,
        view: AgentsView,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = a.palette();
        let selected = self.agents_view == view;
        div()
            .id(SharedString::from(format!("agents-nav-{}", view.id())))
            .w_full()
            .h(px(30.))
            .px(px(8.))
            .rounded(a.radius())
            .bg(if selected {
                p.selected.gpui()
            } else {
                transparent_black()
            })
            .hover(|st| st.bg(p.hover.gpui()).text_color(p.ink.gpui()))
            .text_color(if selected {
                p.ink.gpui()
            } else {
                p.muted.gpui()
            })
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(move |app, _, window, cx| {
                app.select_agents_view(view, window, cx);
            }))
            .child(agents_view_icon(view).render(px(14.)))
            .child(
                Text::new(a, view.label())
                    .role(TextRole::Caption)
                    .medium(selected)
                    .muted(!selected),
            )
            .into_any_element()
    }

    // ---------- 1. sessions (Fleet view) ----------
    fn render_agents_sessions(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let total_cost: f64 = self.sessions.iter().filter_map(|ses| ses.cost).sum();
        let running = self.active_sessions.len();
        let attention = self.attention_sessions.len();

        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Sessions Fleet")
                    .eyebrow("EXECUTION")
                    .description("All active, waiting, and recent agent sessions across projects."),
            )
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
            );

        for ses in self.sessions.iter().take(30) {
            let sid = ses.id.clone();
            let sid_arch = sid.clone();
            let is_running = self.active_sessions.contains(&sid);
            let needs_att = self.attention_sessions.contains(&sid);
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
                                    Text::new(a, session_display_title(ses))
                                        .role(TextRole::Body)
                                        .medium(true),
                                )
                                .child(
                                    Text::new(
                                        a,
                                        format!(
                                            "{} · {} · ${:.2}",
                                            directory_basename(&ses.location.directory),
                                            ses.agent.as_deref().unwrap_or("build"),
                                            ses.cost.unwrap_or(0.0)
                                        ),
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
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
                                        SharedString::from(format!("fl-open-{sid}")),
                                        "Open",
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.select_session(sid.clone(), window, cx);
                                    })),
                                )
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("fl-arch-{sid_arch}")),
                                        "Archive",
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.archive_session(sid_arch.clone(), window, cx);
                                    })),
                                ),
                        ),
                ),
            );
        }
        root.into_any_element()
    }

    // ---------- 2. tasks (Task graph & reconciliation) ----------
    fn render_agents_tasks(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Tasks & Worktree Integration")
                    .eyebrow("EXECUTION")
                    .description("Persisted session task graph, blockers, and delegated assignments."),
            )
            .child(
                Button::new(a, "btn-refresh-tasks", "Refresh Task Graph")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::Tasks, window, cx);
                    })),
            );

        if self.active_session.todos.is_empty() && self.task_graph.is_none() {
            root = root.child(
                EmptyState::new(a, "tasks-empty", "No active tasks in selected session")
                    .description("Tasks created via todowrite appear here with dependency state."),
            );
        } else {
            for (idx, todo) in self.active_session.todos.iter().take(40).enumerate() {
                let tone = match todo.status.as_str() {
                    "completed" => Tone::Success,
                    "in_progress" => Tone::Info,
                    "blocked" => Tone::Warning,
                    _ => Tone::Neutral,
                };
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, truncate_chars(todo.display_label(), 80))
                                    .role(TextRole::Body),
                            )
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("hub-todo-{idx}")),
                                    format!("{} · {}", todo.status, todo.priority),
                                )
                                .tone(tone),
                            ),
                    ),
                );
            }
            if let Some(ref graph) = self.task_graph {
                let pretty = serde_json::to_string_pretty(graph).unwrap_or_default();
                root = root
                    .child(Eyebrow::new(a, "Dependency Graph (/todo/graph)"))
                    .child(CodeBlock::new(
                        a,
                        "task-graph-json",
                        pretty.chars().take(4000).collect::<String>(),
                    ));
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
                    .description("Recurring scheduled agent prompts (including autonomous PR review loops)."),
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
                        div()
                            .flex()
                            .gap(s.gap_sm())
                            .child(
                                Button::new(a, "btn-create-auto", "Create Automation")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.create_automation_from_inputs(window, cx);
                                    })),
                            )
                            .child(
                                Button::new(a, "btn-refresh-auto", "Refresh")
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, window, cx| {
                                        app.load_agents_view_data(
                                            AgentsView::Automations,
                                            window,
                                            cx,
                                        );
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
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(
                                            a,
                                            auto.name.clone().unwrap_or_else(|| auto.id.clone()),
                                        )
                                        .role(TextRole::Body)
                                        .medium(true),
                                    )
                                    .child(
                                        Text::new(
                                            a,
                                            format!(
                                                "{} · {}",
                                                auto.schedule.as_deref().unwrap_or("manual"),
                                                truncate_chars(
                                                    auto.prompt.as_deref().unwrap_or(""),
                                                    64
                                                )
                                            ),
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    ),
                            )
                            .child(
                                Badge::new(
                                    a,
                                    SharedString::from(format!("auto-st-{idx}")),
                                    auto.status.clone().unwrap_or_else(|| "active".into()),
                                )
                                .tone(Tone::Info),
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
                    .description("Every pending permission, checkpoint, and decision form across sessions."),
            )
            .child(
                Button::new(a, "btn-refresh-inbox", "Refresh Inbox")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::Inbox, window, cx);
                    })),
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
                root = root.child(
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
                                        Text::new(a, format!("Permission · {}", perm.action))
                                            .role(TextRole::Body)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(
                                            a,
                                            perm.message
                                                .clone()
                                                .unwrap_or_else(|| perm.resources.join(", ")),
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("ibx-ok-{}", perm.id)),
                                            "Approve",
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
                                    .child(
                                        Button::new(
                                            a,
                                            SharedString::from(format!("ibx-go-{}", perm.id)),
                                            "Open Session",
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ControlSize::Sm)
                                        .on_click(cx.listener(move |app, _, window, cx| {
                                            app.select_session(sid_open.clone(), window, cx);
                                        })),
                                    ),
                            ),
                    ),
                );
            }

            for form in &self.global_forms {
                let sid = form.session_id.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(a, form.title.clone())
                                            .role(TextRole::Body)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(
                                            a,
                                            format!(
                                                "{} · session {}",
                                                form.kind().unwrap_or("form"),
                                                form.session_id
                                            ),
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    ),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("ibx-form-{}", form.id)),
                                    "Answer in Session →",
                                )
                                .variant(ButtonVariant::Primary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.select_session(sid.clone(), window, cx);
                                })),
                            ),
                    ),
                );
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
                PageHeading::new(a, "External Agent Harnesses (Claude, Codex, ACP)")
                    .eyebrow("EXECUTION")
                    .description("Probe providers, verify authentication, and control active harness runs."),
            )
            .child(self.render_harness_launch_card(a, cx));

        let Some(snap) = self.harnesses.as_ref() else {
            return root
                .child(EmptyState::new(
                    a,
                    "hub-harness-empty",
                    "Harness registry not loaded",
                ))
                .into_any_element();
        };

        for (idx, prov) in snap.providers.iter().enumerate() {
            let pid = prov
                .id
                .clone()
                .unwrap_or_else(|| harness_driver_label(prov.driver).to_lowercase());
            root = root.child(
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
                                    Text::new(
                                        a,
                                        prov.label
                                            .clone()
                                            .unwrap_or_else(|| prov.executable.clone()),
                                    )
                                    .role(TextRole::Body)
                                    .medium(true),
                                )
                                .child(
                                    Text::new(
                                        a,
                                        format!(
                                            "{} · {} · {}",
                                            harness_driver_label(prov.driver),
                                            prov.executable,
                                            prov.version.as_deref().unwrap_or("unprobed")
                                        ),
                                    )
                                    .role(TextRole::Caption)
                                    .muted(true),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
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
                                .child(
                                    Button::new(
                                        a,
                                        SharedString::from(format!("btn-probe-h-{idx}")),
                                        "Probe",
                                    )
                                    .variant(ButtonVariant::Secondary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, window, cx| {
                                        app.probe_harness_provider(pid.clone(), window, cx);
                                    })),
                                ),
                        ),
                ),
            );
        }

        if !snap.runs.is_empty() {
            root = root.child(Eyebrow::new(a, "Active Harness Runs"));
            for (idx, run) in snap.runs.iter().enumerate() {
                let rid = run.id.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                Text::new(
                                    a,
                                    format!(
                                        "{} · {} ({})",
                                        harness_driver_label(run.driver),
                                        directory_basename(&run.directory),
                                        run.state
                                    ),
                                )
                                .role(TextRole::Body),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("btn-int-hrun-{idx}")),
                                    "Interrupt",
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.interrupt_harness_run_action(rid.clone(), window, cx);
                                })),
                            ),
                    ),
                );
            }
        }
        root.into_any_element()
    }

    // ---------- 6. usage (BarChart + KpiCard + MetricStrip) ----------
    fn render_agents_usage(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let total_cost: f64 = self.sessions.iter().filter_map(|ses| ses.cost).sum();
        let total_tokens: f64 = self
            .sessions
            .iter()
            .filter_map(|ses| ses.tokens.as_ref().map(|t| t.total()))
            .sum();

        let categories: Vec<BarCategory> = self
            .sessions
            .iter()
            .filter(|ses| ses.cost.unwrap_or(0.0) > 0.0)
            .take(8)
            .map(|ses| {
                BarCategory::new(
                    truncate_chars(&session_display_title(ses), 12),
                    ses.cost.unwrap_or(0.0),
                )
            })
            .collect();

        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Usage & Cost Analytics")
                    .eyebrow("EXECUTION")
                    .description("Real-time session spend, token volume, and daemon statistics."),
            )
            .child(
                MetricStrip::new(a, "usage-metrics", "Usage summary")
                    .child(KpiCard::new(
                        a,
                        "kpi-cost",
                        "Session Spend",
                        format!("${total_cost:.2}"),
                    ))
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
                Button::new(a, "btn-refresh-usage", "Refresh Server Stats")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::Usage, window, cx);
                    })),
            );

        if !categories.is_empty() {
            root = root.child(Card::new(a).child(BarChart::new(
                a,
                "usage-cost-chart",
                "Cost by Recent Session (USD)",
                categories,
            )));
        }

        if let Some(ref stats) = self.session_stats {
            let pretty = serde_json::to_string_pretty(stats).unwrap_or_default();
            root = root
                .child(Eyebrow::new(a, "Server Usage Stats (/experimental/session/stats)"))
                .child(CodeBlock::new(
                    a,
                    "usage-stats-json",
                    pretty.chars().take(4000).collect::<String>(),
                ));
        }

        root.into_any_element()
    }

    // ---------- 7. project-environments ----------
    fn render_agents_project_envs(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let pretty = self
            .project_envs
            .as_ref()
            .and_then(|v| serde_json::to_string_pretty(v).ok())
            .unwrap_or_else(|| "Click Refresh to inspect project environment recipes.".into());
        div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Project Environments")
                    .eyebrow("WORKSPACES")
                    .description("Per-project setup recipes and environment variables."),
            )
            .child(
                Button::new(a, "btn-refresh-penv", "Refresh")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::ProjectEnvironments, window, cx);
                    })),
            )
            .child(CodeBlock::new(
                a,
                "proj-envs-json",
                pretty.chars().take(5000).collect::<String>(),
            ))
            .into_any_element()
    }

    // ---------- 8. environments (Worker environments) ----------
    fn render_agents_worker_envs(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let pretty = self
            .worker_envs
            .as_ref()
            .and_then(|v| serde_json::to_string_pretty(v).ok())
            .unwrap_or_else(|| "Click Refresh to inspect worker execution environments.".into());
        div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Worker Execution Environments")
                    .eyebrow("WORKSPACES")
                    .description("Container and host environments registered for remote offload."),
            )
            .child(
                Button::new(a, "btn-refresh-wenv", "Refresh")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::Environments, window, cx);
                    })),
            )
            .child(CodeBlock::new(
                a,
                "worker-envs-json",
                pretty.chars().take(5000).collect::<String>(),
            ))
            .into_any_element()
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
                    .description("Create and switch isolated Git worktrees for parallel agents."),
            )
            .child(
                Card::new(a).child(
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
                        )
                        .child(
                            Button::new(a, "btn-refresh-wt", "Refresh")
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, window, cx| {
                                    app.load_agents_view_data(AgentsView::Worktrees, window, cx);
                                })),
                        ),
                ),
            );

        if self.worktrees.is_empty() {
            root = root.child(EmptyState::new(a, "wt-empty", "No worktrees listed yet"));
        } else {
            for (idx, wt) in self.worktrees.iter().enumerate() {
                let path = wt.path.clone();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(
                                            a,
                                            wt.branch
                                                .clone()
                                                .unwrap_or_else(|| directory_basename(&wt.path)),
                                        )
                                        .role(TextRole::Body)
                                        .medium(true),
                                    )
                                    .child(
                                        Text::new(a, wt.path.clone())
                                            .role(TextRole::Code)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("wt-open-{idx}")),
                                    "New Session Here",
                                )
                                .variant(ButtonVariant::Secondary)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(move |app, _, window, cx| {
                                    app.create_session_in(Some(path.clone()), None, window, cx);
                                })),
                            ),
                    ),
                );
            }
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
                    .description("Offload builds, tests, and reviews across local slots and Raspberry Pi / K8s nodes."),
            )
            .child(
                MetricStrip::new(a, "workers-metrics", "Worker pool")
                    .child(KpiCard::new(a, "kpi-w-on", "Online", online.to_string()))
                    .child(KpiCard::new(a, "kpi-w-tun", "Reverse Tunnels", tunnels.to_string()))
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
            root = root.child(
                Card::new(a)
                    .child(Eyebrow::new(a, "Ready-to-run Worker Command"))
                    .child(CodeBlock::new(a, "hub-tunnel-cmd", cmd))
                    .child(
                        Button::new(a, "hub-copy-inv", "Copy Command")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copy_cmd.clone()));
                                app.status_banner = Some("Worker command copied.".into());
                                cx.notify();
                            })),
                    ),
            );
        }

        if let Some(snap) = self.workers.as_ref() {
            for w in &snap.workers {
                let wid = w.worker.id().to_owned();
                root = root.child(
                    Card::new(a).child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(Text::new(a, wid).role(TextRole::Body).medium(true))
                                    .child(
                                        Text::new(a, w.worker.display_address())
                                            .role(TextRole::Code)
                                            .muted(true),
                                    ),
                            )
                            .child(
                                StatusIndicator::new(a, w.connection.clone()).tone(
                                    if w.connection == "online" {
                                        Tone::Success
                                    } else {
                                        Tone::Warning
                                    },
                                ),
                            ),
                    ),
                );
            }
            if !snap.batches.is_empty() {
                root = root.child(Eyebrow::new(a, "Worker Batches"));
                for b in &snap.batches {
                    root = root.child(
                        Card::new(a).child(
                            PropertyPanel::new(a)
                                .title(b.id.clone())
                                .property("Created", b.created_at.clone())
                                .property("Observing", b.observing.to_string())
                                .property("Error", b.error.clone().unwrap_or_else(|| "None".into())),
                        ),
                    );
                }
            }
        }
        root.into_any_element()
    }

    // ---------- 11. hosts (CPU / RAM host resources) ----------
    fn render_agents_hosts(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let s = a.spatial();
        let pretty = self
            .host_resources
            .as_ref()
            .and_then(|v| serde_json::to_string_pretty(v).ok())
            .unwrap_or_else(|| "Click Refresh to inspect live host CPU/RAM telemetry.".into());
        div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Host Resources (CPU & RAM)")
                    .eyebrow("INFRASTRUCTURE")
                    .description("Live host resource utilization from GET /api/resources."),
            )
            .child(
                Button::new(a, "btn-refresh-hosts", "Refresh Resources")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, window, cx| {
                        app.load_agents_view_data(AgentsView::Hosts, window, cx);
                    })),
            )
            .child(CodeBlock::new(
                a,
                "host-res-json",
                pretty.chars().take(5000).collect::<String>(),
            ))
            .into_any_element()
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
                    .description("Inspect server heap telemetry and trigger diagnostic captures."),
            )
            .child(
                div()
                    .flex()
                    .gap(s.gap_sm())
                    .child(
                        Button::new(a, "btn-start-memcap", "Start Memory Capture")
                            .variant(ButtonVariant::Primary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.start_memory_capture_action(window, cx);
                            })),
                    )
                    .child(
                        Button::new(a, "btn-refresh-mem", "Refresh")
                            .variant(ButtonVariant::Secondary)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(|app, _, window, cx| {
                                app.load_agents_view_data(AgentsView::Memory, window, cx);
                            })),
                    ),
            );

        if let Some(ref mem) = self.memory_snapshot {
            let pretty = serde_json::to_string_pretty(mem).unwrap_or_default();
            root = root.child(CodeBlock::new(
                a,
                "mem-snap-json",
                pretty.chars().take(3000).collect::<String>(),
            ));
        }

        for (idx, cap) in self.memory_captures.iter().enumerate() {
            root = root.child(
                Card::new(a).child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(Text::new(a, cap.id.clone()).role(TextRole::Code))
                        .child(
                            Badge::new(
                                a,
                                SharedString::from(format!("mcap-{idx}")),
                                cap.status.clone().unwrap_or_else(|| "done".into()),
                            )
                            .tone(Tone::Info),
                        ),
                ),
            );
        }
        root.into_any_element()
    }
}
