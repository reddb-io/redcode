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
use redcode_app::session::search::looks_like_session_id;
use redcode_client::SessionInfo;
use reddb_design_system_gpui::{
    Appearance, ControlSize, TextRole,
    app::PageHeading,
    base::{
        Badge, Button, ButtonVariant, Card, CardPadding, EmptyState, EmptyStateSize, Eyebrow,
        StatusIndicator, Text, ToggleGroup, ToggleOption, Tone,
    },
    data::{KpiCard, MetricStrip},
    gpui::{
        component::{
            Sizable as _, Size,
            button::{Button as KitButton, ButtonVariants as _},
            input::{InputEvent, InputState},
        },
        prelude::FluentBuilder as _,
        *,
    },
};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{SystemTime, UNIX_EPOCH};

struct HomeSearchMirror {
    input: Entity<InputState>,
    _subs: [Subscription; 2],
}

#[derive(IntoElement)]
struct HomeSessionSearchBar {
    appearance: Appearance,
    shared_filter: Entity<InputState>,
}

impl RenderOnce for HomeSessionSearchBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shared = self.shared_filter.clone();
        let mirror = window.use_keyed_state("home-session-search-mirror", cx, |window, cx| {
            let initial = shared.read(cx).value().to_string();
            let input = cx.new(|cx| {
                let st = InputState::new(window, cx)
                    .placeholder("Search sessions by title, directory, or ses_… ID");
                if initial.is_empty() {
                    st
                } else {
                    st.default_value(initial)
                }
            });
            let shared_out = shared.clone();
            let sub_to_shared = cx.subscribe_in(
                &input,
                window,
                move |_, src, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let next = src.read(cx).value().to_string();
                        if shared_out.read(cx).value().as_ref() != next {
                            shared_out.update(cx, |dst, cx| dst.set_value(next, window, cx));
                        }
                    }
                },
            );
            let input_in = input.clone();
            let sub_from_shared = cx.subscribe_in(
                &shared,
                window,
                move |_, src, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let next = src.read(cx).value().to_string();
                        if input_in.read(cx).value().as_ref() != next {
                            input_in.update(cx, |dst, cx| dst.set_value(next, window, cx));
                        }
                    }
                },
            );
            HomeSearchMirror {
                input,
                _subs: [sub_to_shared, sub_from_shared],
            }
        });

        let local_input = mirror.read(cx).input.clone();
        let shared_val = self.shared_filter.read(cx).value().to_string();
        if local_input.read(cx).value().as_ref() != shared_val {
            let local_sync = local_input.clone();
            window.defer(cx, move |window, cx| {
                local_sync.update(cx, |dst, cx| {
                    if dst.value().as_ref() != shared_val {
                        dst.set_value(shared_val, window, cx);
                    }
                });
            });
        }

        self.appearance.field(
            "home-session-search-input",
            &local_input,
            "Search sessions by title, directory, or session ID",
        )
    }
}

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

        let search_query = self
            .session_filter_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let is_session_id_query = looks_like_session_id(&search_query);
        let search_lc = search_query.to_lowercase();

        // Filter sessions by search query (title, directory, project, or exact ses_... ID),
        // project scope, and drilldown.
        let filtered_sessions: Vec<&SessionInfo> = self
            .sessions
            .iter()
            .filter(|ses| {
                if !search_query.is_empty() {
                    if is_session_id_query {
                        if !ses.id.eq_ignore_ascii_case(&search_query) {
                            return false;
                        }
                    } else {
                        let proj_key = normalize_workspace_key(&ses.location.directory);
                        let proj = project_display_name(
                            &ses.location.directory,
                            project_names.get(&proj_key).map(String::as_str),
                        );
                        let title = session_display_title(ses);
                        let matches_query = title.to_lowercase().contains(&search_lc)
                            || ses.location.directory.to_lowercase().contains(&search_lc)
                            || proj.to_lowercase().contains(&search_lc)
                            || ses.id.to_lowercase().contains(&search_lc)
                            || ses
                                .agent
                                .as_deref()
                                .is_some_and(|ag| ag.to_lowercase().contains(&search_lc));
                        if !matches_query {
                            return false;
                        }
                    }
                }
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

        let status_drilldown = ToggleGroup::new(
            a,
            "home-drill-status",
            "Session status",
            [
                ToggleOption::new("all", format!("All ({})", self.sessions.len())),
                ToggleOption::new("running", format!("Running ({running_count})")),
                ToggleOption::new("attention", format!("Needs me ({attention_count})")),
            ],
        )
        .value(match self.home_drilldown.as_deref() {
            Some("running") => "running",
            Some("attention") => "attention",
            _ => "all",
        })
        .on_change(cx.listener(|app, val: &SharedString, _, cx| {
            app.home_drilldown = match val.as_ref() {
                "running" => Some("running".into()),
                "attention" => Some("attention".into()),
                _ => None,
            };
            cx.notify();
        }));

        let mut drill_row = div()
            .flex()
            .flex_wrap()
            .items_end()
            .gap(s.gap_sm())
            .child(status_drilldown);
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

        let has_filters = self.home_drilldown.is_some()
            || self.home_project_scope.is_some()
            || !search_query.is_empty();
        let sessions_body = if filtered_sessions.is_empty() {
            let mut empty = EmptyState::new(a, "home-sessions-empty", "No matching sessions")
                .size(EmptyStateSize::Small)
                .description(if has_filters {
                    "Clear the active search query, project scope, or drilldown filter, or start a new session."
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
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.home_drilldown = None;
                            app.home_project_scope = None;
                            app.session_filter_input
                                .update(cx, |f, cx| f.set_value("", window, cx));
                            cx.notify();
                        })),
                );
            }
            empty.into_any_element()
        } else {
            sessions_col.into_any_element()
        };

        let search_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(s.gap_sm())
            .child(
                div()
                    .flex_none()
                    .text_color(p.muted.gpui())
                    .child(RcIcon::Search.render(px(14.))),
            )
            .child(div().flex_1().min_w_0().child(HomeSessionSearchBar {
                appearance: a.clone(),
                shared_filter: self.session_filter_input.clone(),
            }))
            .when(is_session_id_query, |row| {
                row.child(Badge::new(a, "home-search-id-badge", "Session ID").tone(Tone::Info))
            })
            .when(!search_query.is_empty(), |row| {
                row.child(icon_button(
                    a,
                    "home-search-clear",
                    RcIcon::Close,
                    "Clear session search",
                    false,
                    false,
                    cx.listener(|app, _, window, cx| {
                        app.session_filter_input
                            .update(cx, |f, cx| f.set_value("", window, cx));
                        cx.notify();
                    }),
                ))
            });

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
                            )
                            .action(icon_button(
                                a,
                                "home-open-settings",
                                RcIcon::Settings,
                                "Settings (Ctrl+,)",
                                false,
                                false,
                                cx.listener(|app, _, _, cx| {
                                    app.toggle_settings_modal(cx);
                                }),
                            )),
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
                            .child(search_row)
                            .child(sessions_body),
                    ),
            )
            .into_any_element()
    }
}
