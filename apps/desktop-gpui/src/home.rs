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
    matches_session_search, session_display_title, session_search_words, truncate_chars,
};
use redcode_app::session::search::looks_like_session_id;
use redcode_client::SessionInfo;
use reddb_design_system_gpui::{
    Appearance, ControlSize, SeriesRole, TextRole,
    app::PageHeading,
    base::{
        Badge, Button, ButtonVariant, Card, CardPadding, EmptyState, EmptyStateSize, Eyebrow,
        RadialProgress, StatusIndicator, Text, ToggleGroup, ToggleOption, Tone,
    },
    data::{
        BarCategory, BarChart, BreakdownBar, BreakdownItem, ChartSize, CompositeChart, KpiCard,
        MetricStrip, Sparkline, SparklineVariant, TimeSeries, TimeSeriesDataset, TimeSeriesPoint,
    },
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
use serde_json::Value;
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

fn format_bytes_human(bytes: f64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes >= GIB {
        format!("{:.2} GiB", bytes / GIB)
    } else {
        format!("{:.1} MiB", bytes / MIB)
    }
}

fn format_latency_ms(ms: Option<f64>) -> String {
    match ms {
        None => "—".into(),
        Some(v) if v < 1000.0 => format!("{} ms", v.round() as i64),
        Some(v) => format!("{:.1} s", v / 1000.0),
    }
}

fn format_tps(tps: Option<f64>) -> String {
    match tps {
        Some(v) if v.is_finite() && v > 0.0 => {
            // Suppress burst-delivery spikes (> 5,000 tok/s from sub-millisecond buffered chunks).
            let clamped = v.min(5_000.0);
            if clamped < 10.0 {
                format!("{clamped:.1} tok/s")
            } else {
                format!("{} tok/s", clamped.round() as i64)
            }
        }
        _ => "—".into(),
    }
}

fn short_day_label(iso_date: &str) -> String {
    // Expects YYYY-MM-DD -> MM-DD
    if iso_date.len() >= 10 {
        iso_date[5..10].to_owned()
    } else {
        iso_date.to_owned()
    }
}

impl RedcodeDesktop {
    pub fn render_home_dashboard(&self, a: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let surface_a = a.with_control_size(ControlSize::Sm);
        let a = &surface_a;
        let p = a.palette();
        let s = a.spatial();
        let weak = cx.entity().downgrade();
        let now_ms = now_epoch_ms();

        // Map normalized workspace keys -> explicit project names from `self.projects`
        let mut project_names: BTreeMap<String, String> = BTreeMap::new();
        let mut seen_scope_keys: BTreeSet<String> = BTreeSet::new();
        let mut scope_dirs: Vec<(String, String)> = Vec::new();
        for pr in &self.projects {
            if let Some(dir) = pr.directory.as_deref().or(pr.worktree.as_deref()) {
                let key = normalize_workspace_key(dir);
                if let Some(name) = pr.name.as_deref().filter(|n| !n.is_empty()) {
                    project_names.insert(key.clone(), name.to_owned());
                }
                if seen_scope_keys.insert(key.clone()) {
                    scope_dirs.push((key, dir.to_owned()));
                }
            }
        }
        // Also merge directories from sessions so ad-hoc sessions still appear in scope filter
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
                move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.home_project_scope = None;
                        app.home_worktree_filter = None;
                        app.load_home_data(window, cx);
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
            scope_actions.push(GhostMenuItem::new(format!("{mark}{label}"), move |window, cx| {
                let _ = w.update(cx, |app, cx| {
                    app.home_project_scope = Some(d.clone());
                    app.home_worktree_filter = None;
                    app.load_home_data(window, cx);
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

        // Worktree filter dropdown when multiple worktrees are known
        let wt_actions = if self.worktrees.len() > 1 {
            let mut items = vec![GhostMenuItem::new(
                if self.home_worktree_filter.is_none() {
                    "✓ All worktrees"
                } else {
                    "All worktrees"
                },
                {
                    let w = weak.clone();
                    move |window, cx| {
                        let _ = w.update(cx, |app, cx| {
                            app.home_worktree_filter = None;
                            app.load_home_data(window, cx);
                            cx.notify();
                        });
                    }
                },
            )];
            for wt in &self.worktrees {
                let w = weak.clone();
                let wt_dir = wt.path.clone();
                let label = wt
                    .branch
                    .clone()
                    .unwrap_or_else(|| project_display_name(&wt.path, None));
                let mark = if self.home_worktree_filter.as_deref() == Some(wt.path.as_str()) {
                    "✓ "
                } else {
                    ""
                };
                items.push(GhostMenuItem::new(format!("{mark}{label}"), move |window, cx| {
                    let _ = w.update(cx, |app, cx| {
                        app.home_worktree_filter = Some(wt_dir.clone());
                        app.load_home_data(window, cx);
                        cx.notify();
                    });
                }));
            }
            Some(items)
        } else {
            None
        };

        let search_query = self
            .session_filter_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let is_session_id_query = looks_like_session_id(&search_query);
        let words = session_search_words(&search_query);

        let source_sessions: &[SessionInfo] = if self.home_show_archived {
            &self.archived_sessions
        } else {
            &self.sessions
        };

        // A rename can arrive while history is in flight. Always prefer the live record.
        let known: BTreeSet<&str> = if words.is_empty() {
            BTreeSet::new()
        } else {
            source_sessions.iter().map(|item| item.id.as_str()).collect()
        };
        let filtered_sessions: Vec<&SessionInfo> = source_sessions
            .iter()
            .chain(self.home_search_results.iter().filter(|row| {
                !words.is_empty() && !known.contains(row.id.as_str())
            }))
            .filter(|ses| {
                if !words.is_empty() {
                    let proj_key = normalize_workspace_key(&ses.location.directory);
                    let proj = project_display_name(&ses.location.directory, project_names.get(&proj_key).map(String::as_str));
                    if ses.parent_id.is_some() || !matches_session_search(ses, &words, &proj) {
                        return false;
                    }
                }
                if self.home_worktree_filter.is_none() && let Some(scope_key) = active_scope_key.as_deref()
                    && normalize_workspace_key(&ses.location.directory) != scope_key
                {
                    return false;
                }
                if let Some(wt_dir) = self.home_worktree_filter.as_deref()
                    && normalize_workspace_key(&ses.location.directory)
                        != normalize_workspace_key(wt_dir)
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
        let harness_providers = self.harnesses.as_ref().map_or(0, |h| h.providers.len());
        let mcp_connected = self
            .mcp_servers
            .iter()
            .filter(|m| m.status_label() == "connected")
            .count();

        // Parse server `SessionStatsInfo` (from `GET /api/experimental/session/stats`)
        let stats_root = self
            .session_stats
            .as_ref()
            .map(|v| v.get("data").unwrap_or(v));
        let stats_sessions = stats_root
            .and_then(|v| v.get("sessions").and_then(Value::as_u64))
            .unwrap_or(self.sessions.len() as u64);
        let stats_prompts = stats_root.and_then(|v| v.get("prompts").and_then(Value::as_u64));
        let stats_steps = stats_root.and_then(|v| v.get("steps").and_then(Value::as_u64));
        let stats_cost = stats_root
            .and_then(|v| v.get("cost").and_then(Value::as_f64))
            .unwrap_or(total_cost);

        // Daily activity categories (prefer server `stats.activity`, fallback to local session timestamps)
        let mut daily_bars: Vec<BarCategory> = stats_root
            .and_then(|v| v.get("activity").and_then(Value::as_array))
            .map(|arr| {
                arr.iter()
                    .filter_map(|pt| {
                        let date = pt.get("date").and_then(Value::as_str)?;
                        let steps = pt
                            .get("steps")
                            .or_else(|| pt.get("sessions"))
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0);
                        Some(BarCategory::new(short_day_label(date), steps))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if daily_bars.is_empty() && !self.sessions.is_empty() {
            // Local 7-day fallback histogram so the Daily Activity chart is always informative
            const DAY_MS: u64 = 86_400_000;
            let mut counts = [0u64; 7];
            for ses in &self.sessions {
                if let Some(ts) = ses.time.as_ref().and_then(|t| t.updated.or(t.created)) {
                    let age_days = now_ms.saturating_sub(ts) / DAY_MS;
                    if age_days < 7 {
                        counts[(6 - age_days) as usize] += 1;
                    }
                }
            }
            let labels = ["-6d", "-5d", "-4d", "-3d", "-2d", "Yest", "Today"];
            for (lbl, cnt) in labels.iter().zip(counts.iter()) {
                daily_bars.push(BarCategory::new(*lbl, *cnt as f64));
            }
        }
        let daily_spark_values: Vec<f64> = stats_root
            .and_then(|v| v.get("activity").and_then(Value::as_array))
            .map(|arr| {
                arr.iter()
                    .map(|pt| pt.get("steps").and_then(Value::as_f64).unwrap_or(0.0))
                    .collect()
            })
            .unwrap_or_default();

        // Top models (prefer server `stats.models` by steps, fallback to local session counts)
        let mut top_models: Vec<(String, String, u64)> = stats_root
            .and_then(|v| v.get("models").and_then(Value::as_array))
            .map(|arr| {
                let mut rows: Vec<(String, String, u64)> = arr
                    .iter()
                    .filter_map(|item| {
                        let model = item.get("model")?;
                        let id = model.get("id").and_then(Value::as_str)?;
                        let provider = model
                            .get("providerID")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let steps = item.get("steps").and_then(Value::as_u64).unwrap_or(0);
                        let label = if provider.is_empty() {
                            id.to_owned()
                        } else {
                            format!("{provider}/{id}")
                        };
                        Some((id.to_owned(), label, steps))
                    })
                    .collect();
                rows.sort_by_key(|r| std::cmp::Reverse(r.2));
                rows.truncate(5);
                rows
            })
            .unwrap_or_default();
        if top_models.is_empty() {
            let mut model_counts: BTreeMap<String, u64> = BTreeMap::new();
            for ses in &self.sessions {
                if let Some(mid) = ses.model.as_ref().and_then(|m| m.model_id.as_ref()) {
                    *model_counts.entry(mid.clone()).or_insert(0) += 1;
                }
            }
            let mut rows: Vec<(String, String, u64)> = model_counts
                .into_iter()
                .map(|(id, cnt)| (id.clone(), id, cnt))
                .collect();
            rows.sort_by_key(|r| std::cmp::Reverse(r.2));
            rows.truncate(5);
            top_models = rows;
        }

        // Section 2: Period Filter + Activity KPI strip + Daily Activity Chart + Top Models
        let period_toggle = ToggleGroup::new(
            a,
            "home-period-toggle",
            "Activity period",
            [
                ToggleOption::new("all", "All"),
                ToggleOption::new("today", "Today"),
                ToggleOption::new("yesterday", "Yesterday"),
                ToggleOption::new("last_7d", "7d"),
                ToggleOption::new("last_30d", "30d"),
            ],
        )
        .value(self.home_period)
        .on_change(cx.listener(|app, val: &SharedString, window, cx| {
            let next: &'static str = match val.as_ref() {
                "today" => "today",
                "yesterday" => "yesterday",
                "last_7d" => "last_7d",
                "last_30d" => "last_30d",
                _ => "all",
            };
            app.set_home_period(next, window, cx);
        }));

        let mut steps_kpi = KpiCard::new(
            a,
            "home-kpi-steps",
            if stats_steps.is_some() {
                "Steps"
            } else {
                "Needs me"
            },
            stats_steps
                .map(|v| v.to_string())
                .unwrap_or_else(|| attention_count.to_string()),
        );
        if daily_spark_values.len() > 1 {
            steps_kpi = steps_kpi.sparkline(
                Sparkline::new(
                    a,
                    "home-kpi-steps-spark",
                    "Daily steps trend",
                    daily_spark_values.iter().copied(),
                )
                .variant(SparklineVariant::Area)
                .series(SeriesRole::One),
            );
        }

        let mut activity_metrics = MetricStrip::new(a, "home-activity-strip", "Activity summary")
            .child(KpiCard::new(
                a,
                "home-kpi-ses",
                "Sessions",
                stats_sessions.to_string(),
            ))
            .child(KpiCard::new(
                a,
                "home-kpi-prompts",
                if stats_prompts.is_some() {
                    "Prompts"
                } else {
                    "Running"
                },
                stats_prompts
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| running_count.to_string()),
            ))
            .child(steps_kpi)
            .child(KpiCard::new(
                a,
                "home-kpi-cost",
                "Total Spend",
                format!("${stats_cost:.2}"),
            ));
        if stats_prompts.is_some() {
            activity_metrics = activity_metrics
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
                ));
        }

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
            .items_center()
            .justify_between()
            .gap(s.gap_sm())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(s.gap_sm())
                    .child(status_drilldown)
                    .when(self.home_drilldown.is_some(), |row| {
                        row.child(
                            Button::new(a, "home-drill-clear", "Clear filter")
                                .variant(ButtonVariant::Ghost)
                                .size(ControlSize::Sm)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    app.home_drilldown = None;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .child(
                Button::new(
                    a,
                    "home-toggle-charts",
                    if self.home_activity_expanded {
                        "Hide charts"
                    } else {
                        "Show charts"
                    },
                )
                .variant(ButtonVariant::Ghost)
                .size(ControlSize::Sm)
                .on_click(cx.listener(|app, _, _, cx| {
                    app.home_activity_expanded = !app.home_activity_expanded;
                    cx.notify();
                })),
            );
        if self.home_worktree_filter.is_some() {
            drill_row = drill_row.child(
                Badge::new(a, "home-wt-active", "Worktree filtered").tone(Tone::Info),
            );
        }

        // Expandable Activity Charts: Daily Activity BarChart + Top Models BreakdownBar & drilldown list
        let activity_charts_panel = if self.home_activity_expanded {
            let chart_title = if stats_steps.is_some() {
                "Daily Activity (Steps)"
            } else {
                "Daily Activity (Sessions)"
            };
            let daily_chart_card = Card::new(a)
                .id("home-daily-activity-card")
                .padding(CardPadding::Sm)
                .child(
                    BarChart::new(a, "home-daily-activity-chart", chart_title, daily_bars)
                        .size(ChartSize::Small)
                        .series(SeriesRole::One),
                );

            let breakdown_items: Vec<BreakdownItem> = top_models
                .iter()
                .enumerate()
                .map(|(i, (id, label, cnt))| {
                    BreakdownItem::new(
                        SharedString::from(format!("hm-{i}-{id}")),
                        truncate_chars(label, 24),
                        *cnt as f64,
                    )
                })
                .collect();
            let mut models_card_body = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(s.gap_sm())
                .child(Eyebrow::new(a, "Top Models (click to filter)"));
            if !breakdown_items.is_empty()
                && let Ok(bar) =
                    BreakdownBar::new(a, "home-models-breakdown", "Top models", breakdown_items)
            {
                models_card_body = models_card_body.child(bar);
            }
            if top_models.is_empty() {
                models_card_body = models_card_body.child(
                    Text::new(a, "No model activity recorded for this period.")
                        .role(TextRole::Caption)
                        .muted(true),
                );
            } else {
                for (idx, (mid, label, cnt)) in top_models.iter().enumerate() {
                    let m_click = mid.clone();
                    let active = self.home_drilldown.as_deref() == Some(mid.as_str());
                    models_card_body = models_card_body.child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Button::new(
                                    a,
                                    SharedString::from(format!("home-drill-model-{idx}")),
                                    truncate_chars(label, 34),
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
                            )
                            .child(
                                Text::new(
                                    a,
                                    format!(
                                        "{cnt} {}",
                                        if stats_steps.is_some() {
                                            "steps"
                                        } else {
                                            "sessions"
                                        }
                                    ),
                                )
                                .role(TextRole::Caption)
                                .muted(true),
                            ),
                    );
                }
            }
            let models_card = Card::new(a)
                .id("home-top-models-card")
                .padding(CardPadding::Sm)
                .child(models_card_body);

            Some(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(s.gap_md())
                    .child(div().flex_1().min_w(px(280.)).child(daily_chart_card))
                    .child(div().flex_1().min_w(px(280.)).child(models_card)),
            )
        } else {
            None
        };

        // Section 3: Runtime & Performance Telemetry (matching `runtime.react.tsx`)
        let daemon_status = match &self.connection {
            ConnectionState::Connected(_) => "Connected",
            ConnectionState::Connecting => "Connecting",
            ConnectionState::Disconnected(_) => "Offline",
        };
        let (host_cpu_pct, host_used_bytes, host_total_bytes) = self
            .host_resources
            .as_ref()
            .map(crate::app_actions::parse_host_resources)
            .unwrap_or((None, None, None));
        let sys_root = self
            .system_info
            .as_ref()
            .map(|v| v.get("data").unwrap_or(v));
        let server_mem_bytes = sys_root
            .and_then(|v| v.get("memory"))
            .and_then(Value::as_f64);
        let active_executions = sys_root
            .and_then(|v| v.get("activity"))
            .and_then(|act| act.get("activeExecutions"))
            .and_then(Value::as_u64);
        let clients_obj = sys_root.and_then(|v| v.get("clients"));
        let clients_total = clients_obj
            .and_then(|c| c.get("total"))
            .and_then(Value::as_u64);
        let clients_desc = clients_obj.map(|c| {
            crate::app_actions::client_summary(
                clients_total,
                ["desktop", "web", "tui"].map(|key| c.get(key).and_then(Value::as_u64)),
            )
        });
        let total_db_sessions = sys_root
            .and_then(|v| v.get("counts"))
            .and_then(|c| c.get("sessions"))
            .and_then(Value::as_u64);

        let server_mem_trend: Vec<f64> = self
            .resource_history
            .iter()
            .filter_map(|sample| sample.server_mem_gib)
            .collect();
        let cpu_trend: Vec<f64> = self
            .resource_history
            .iter()
            .filter_map(|sample| sample.cpu_pct)
            .collect();

        let mut server_mem_kpi = KpiCard::new(
            a,
            "home-rt-srv-mem",
            "Server Memory",
            server_mem_bytes
                .map(format_bytes_human)
                .unwrap_or_else(|| daemon_status.to_owned()),
        );
        if let (Some(srv), Some(tot)) = (server_mem_bytes, host_total_bytes)
            && tot > 0.0
        {
            server_mem_kpi = server_mem_kpi.progress(((srv / tot) * 100.0) as f32);
        }
        if server_mem_trend.len() > 1 {
            server_mem_kpi = server_mem_kpi.sparkline(
                Sparkline::new(
                    a,
                    "home-rt-srv-mem-spark",
                    "Server memory trend",
                    server_mem_trend.iter().copied(),
                )
                .variant(SparklineVariant::Area)
                .series(SeriesRole::Two),
            );
        }

        let desktop_mem_trend: Vec<f64> = self
            .resource_history
            .iter()
            .map(|sample| sample.desktop_mem_mib)
            .collect();
        let desktop_mem_str = if self.desktop_rss_bytes > 0 {
            format_bytes_human(self.desktop_rss_bytes as f64)
        } else {
            "—".into()
        };
        let mut desktop_mem_kpi =
            KpiCard::new(a, "home-rt-desktop-mem", "Desktop Memory", desktop_mem_str)
                .description("Native Rust GPUI");
        if desktop_mem_trend.len() > 1 {
            desktop_mem_kpi = desktop_mem_kpi.sparkline(
                Sparkline::new(
                    a,
                    "home-rt-desktop-mem-spark",
                    "Desktop memory trend",
                    desktop_mem_trend.iter().copied(),
                )
                .variant(SparklineVariant::Line)
                .series(SeriesRole::One),
            );
        }
        let mut cpu_kpi = KpiCard::new(
            a,
            "home-rt-cpu",
            "Host CPU & Execs",
            host_cpu_pct
                .map(|c| format!("{c:.1}%"))
                .unwrap_or_else(|| "—".into()),
        )
        .description(format!(
            "{} active execs · {}",
            active_executions.unwrap_or(0),
            if self.sse_connected {
                "SSE live"
            } else {
                daemon_status
            }
        ));
        if let Some(c) = host_cpu_pct {
            cpu_kpi = cpu_kpi.progress(c as f32);
        }
        if cpu_trend.len() > 1 {
            cpu_kpi = cpu_kpi.sparkline(
                Sparkline::new(
                    a,
                    "home-rt-cpu-spark",
                    "Host CPU trend",
                    cpu_trend.iter().copied(),
                )
                .variant(SparklineVariant::Line)
                .series(SeriesRole::Three),
            );
        }

        let mut clients_kpi = KpiCard::new(
            a,
            "home-rt-clients",
            "Connected Clients",
            clients_total
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".into()),
        );
        if let Some(desc) = clients_desc {
            clients_kpi = clients_kpi.description(desc);
        }

        let mut sessions_rt_kpi = KpiCard::new(
            a,
            "home-rt-sessions",
            "Active / Total Sessions",
            format!("{running_count}/{}", total_db_sessions.unwrap_or(self.sessions.len() as u64)),
        );
        if let Some(used) = host_used_bytes
            && let Some(tot) = host_total_bytes
        {
            sessions_rt_kpi = sessions_rt_kpi.description(format!(
                "Host RAM {}/{}",
                format_bytes_human(used),
                format_bytes_human(tot)
            ));
        }

        let runtime_grid = MetricStrip::new(a, "home-runtime-strip", "Runtime telemetry")
            .child(server_mem_kpi)
            .child(desktop_mem_kpi)
            .child(cpu_kpi)
            .child(sessions_rt_kpi)
            .child(
                KpiCard::new(
                    a,
                    "home-rt-wrk",
                    "Workers",
                    format!("{workers_online}/{workers_total}"),
                )
                .description(format!("{} worktrees", self.worktrees.len())),
            )
            .child(
                KpiCard::new(
                    a,
                    "home-rt-hrn",
                    "ACP Harnesses",
                    format!("{harness_runs} runs"),
                )
                .description(format!("{harness_providers} providers")),
            )
            .child(
                KpiCard::new(
                    a,
                    "home-rt-mcp",
                    "MCP Connected",
                    format!("{mcp_connected}/{}", self.mcp_servers.len()),
                )
                .description(format!("{} projects", scope_dirs.len())),
            )
            .child(clients_kpi);

        // Model Performance card (`GET /api/performance`: Latency P50/P95, Throughput P50, Providers & Models)
        let perf_root = self
            .server_performance
            .as_ref()
            .map(|v| v.get("data").unwrap_or(v));
        let perf_requests = perf_root
            .and_then(|v| v.get("requests"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let perf_card = if let Some(perf) = perf_root.filter(|_| perf_requests > 0) {
            let errors = perf.get("errors").and_then(Value::as_u64).unwrap_or(0);
            let p50 = perf.get("latencyP50").and_then(Value::as_f64);
            let p95 = perf.get("latencyP95").and_then(Value::as_f64);
            let tps = perf.get("throughputP50").and_then(Value::as_f64);

            let perf_kpis = MetricStrip::new(a, "home-perf-strip", "Model performance")
                .child(KpiCard::new(
                    a,
                    "home-perf-p50",
                    "Latency P50",
                    format_latency_ms(p50),
                ))
                .child(KpiCard::new(
                    a,
                    "home-perf-p95",
                    "Latency P95",
                    format_latency_ms(p95),
                ))
                .child(KpiCard::new(
                    a,
                    "home-perf-tps",
                    "Throughput P50",
                    format_tps(tps),
                ));

            let mut providers_col = div()
                .flex_1()
                .min_w(px(220.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(Eyebrow::new(a, "Providers (24h)"));
            if let Some(arr) = perf.get("providers").and_then(Value::as_array) {
                for item in arr.iter().take(3) {
                    let pid = item
                        .get("providerID")
                        .and_then(Value::as_str)
                        .unwrap_or("provider");
                    let lat = format_latency_ms(item.get("latencyP50").and_then(Value::as_f64));
                    let rate = format_tps(item.get("throughputP50").and_then(Value::as_f64));
                    let reqs = item.get("requests").and_then(Value::as_u64).unwrap_or(0);
                    providers_col = providers_col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(Text::new(a, pid.to_owned()).role(TextRole::Caption).medium(true))
                            .child(
                                Text::new(a, format!("{lat} · {rate} · {reqs} req"))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    );
                }
            }

            let mut models_col = div()
                .flex_1()
                .min_w(px(220.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(Eyebrow::new(a, "Models (24h)"));
            if let Some(arr) = perf.get("models").and_then(Value::as_array) {
                for item in arr.iter().take(3) {
                    let mid = item
                        .get("model")
                        .and_then(|m| m.get("id"))
                        .and_then(Value::as_str)
                        .unwrap_or("model");
                    let lat = format_latency_ms(item.get("latencyP50").and_then(Value::as_f64));
                    let rate = format_tps(item.get("throughputP50").and_then(Value::as_f64));
                    models_col = models_col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(s.gap_sm())
                            .child(
                                Text::new(a, truncate_chars(mid, 28))
                                    .role(TextRole::Caption)
                                    .medium(true),
                            )
                            .child(
                                Text::new(a, format!("{lat} · {rate}"))
                                    .role(TextRole::Caption)
                                    .muted(true),
                            ),
                    );
                }
            }

            Some(
                Card::new(a)
                    .id("home-model-performance-card")
                    .padding(CardPadding::Sm)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(Eyebrow::new(a, "Model Performance (Last 24h)"))
                                    .child(
                                        Text::new(
                                            a,
                                            format!("{perf_requests} responses · {errors} errors"),
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    ),
                            )
                            .child(perf_kpis)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_wrap()
                                    .gap(s.gap_md())
                                    .child(providers_col)
                                    .child(models_col),
                            ),
                    ),
            )
        } else {
            None
        };

        // Live Host & Server Resource History CompositeChart (`TimeSeries` + `RadialProgress` gauges)
        let resource_history_chart = {
            let host_mem_pct = match (host_used_bytes, host_total_bytes) {
                (Some(u), Some(t)) if t > 0.0 => Some(((u / t) * 100.0) as f32),
                _ => None,
            };
            let gauges_row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(s.gap_lg())
                .when_some(host_mem_pct, |row, pct| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                RadialProgress::new(
                                    a,
                                    "home-host-ram-ring",
                                    "Host RAM usage",
                                    Some(pct),
                                )
                                .tone(if pct > 85.0 { Tone::Warning } else { Tone::Info }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(a, "Host RAM")
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(
                                            a,
                                            format!(
                                                "{} / {}",
                                                format_bytes_human(host_used_bytes.unwrap_or(0.0)),
                                                format_bytes_human(host_total_bytes.unwrap_or(0.0)),
                                            ),
                                        )
                                        .role(TextRole::Caption)
                                        .muted(true),
                                    ),
                            ),
                    )
                })
                .when_some(host_cpu_pct, |row, pct| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(s.gap_sm())
                            .child(
                                RadialProgress::new(
                                    a,
                                    "home-host-cpu-ring",
                                    "Host CPU usage",
                                    Some(pct as f32),
                                )
                                .tone(if pct > 80.0 {
                                    Tone::Warning
                                } else {
                                    Tone::Success
                                }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        Text::new(a, "Host CPU")
                                            .role(TextRole::Caption)
                                            .medium(true),
                                    )
                                    .child(
                                        Text::new(a, format!("{pct:.1}% utilization"))
                                            .role(TextRole::Caption)
                                            .muted(true),
                                    ),
                            ),
                    )
                });

            let mut composite = CompositeChart::new(a)
                .title("Runtime Resource History (Live 5s)")
                .series("Host Memory (GiB)", Tone::Info)
                .series("Server Memory (GiB)", Tone::Success)
                .series("Desktop Memory (GiB)", Tone::Info)
                .series("Host CPU (%)", Tone::Warning)
                .child(gauges_row);

            let squares = self.harness_control.monitor_squares;
            composite = composite.child(
                ToggleGroup::new(a, "home-resource-display", "Chart style", [
                    ToggleOption::new("line", "Lines"),
                    ToggleOption::new("squares", "Squares"),
                ]).value(if squares { "squares" } else { "line" })
                .on_change(cx.listener(|app, value: &SharedString, _, cx| {
                    app.harness_control.monitor_squares = value.as_ref() == "squares";
                    cx.notify();
                })),
            );
            if squares && self.resource_history.len() > 1 {
                use reddb_design_system_gpui::data::Heatmap;
                let skip = self.resource_history.len().saturating_sub(48);
                for (index, title) in ["Host RAM", "Server RSS", "Host CPU", "Desktop RSS"].iter().enumerate() {
                    let series: Vec<_> = self.resource_history.iter().skip(skip)
                        .map(|pt| match index {
                            0 => pt.host_mem_gib,
                            1 => pt.server_mem_gib,
                            2 => pt.cpu_pct,
                            _ => (pt.desktop_mem_mib > 0.).then_some(pt.desktop_mem_mib / 1024.),
                        }).collect();
                    let peak = if index == 2 { 100.0 } else { series.iter().flatten().copied().fold(0.001, f64::max) };
                    let rows = (0..6).rev().map(|n| series.iter().map(|v| match v {
                        None => 0.5,
                        Some(v) if v / peak > n as f64 / 6.0 => 1.0,
                        _ => 0.0,
                    }).collect()).collect();
                    composite = composite.child(Heatmap::new(a, rows).title(*title));
                }
                composite = composite.child(Text::new(a,"Oldest to newest · RAM relative to peak · CPU up to 100% · Gray indicates missing samples").role(TextRole::Caption));
            } else if self.resource_history.len() > 1 {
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

                let desktop_pts: Vec<_> = self.resource_history.iter()
                    .map(|pt| TimeSeriesPoint::new(pt.ts_ms, (pt.desktop_mem_mib > 0.).then_some(pt.desktop_mem_mib / 1024.)))
                    .collect();
                let mem_chart = TimeSeries::new(
                    a,
                    "home-runtime-mem-ts",
                    "Memory (GiB)",
                    [
                        TimeSeriesDataset::new("Host RAM", host_pts).series(SeriesRole::One),
                        TimeSeriesDataset::new("Server RSS", srv_pts).series(SeriesRole::Two),
                        TimeSeriesDataset::new("Desktop RSS", desktop_pts).series(SeriesRole::Four),
                    ],
                )
                .size(ChartSize::Small)
                .monitor(reddb_design_system_gpui::data::MonitorOptions {
                    unit: "GiB".into(), show_time: true, window: Some(48), ..Default::default()
                });

                let cpu_chart = TimeSeries::new(
                    a,
                    "home-runtime-cpu-ts",
                    "CPU (%)",
                    [TimeSeriesDataset::new("CPU %", cpu_pts).series(SeriesRole::Three)],
                )
                .size(ChartSize::Small)
                .monitor(reddb_design_system_gpui::data::MonitorOptions {
                    unit: "%".into(), value_domain: Some((0.,100.)), show_time: true, window: Some(48), ..Default::default()
                });

                composite = composite.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .gap(s.gap_md())
                        .child(div().flex_1().min_w(px(260.)).child(mem_chart))
                        .child(div().flex_1().min_w(px(260.)).child(cpu_chart)),
                );
            } else {
                composite = composite.child(
                    Text::new(
                        a,
                        "Sampling host & server resources every 5s — live time-series chart appears after 2 samples.",
                    )
                    .role(TextRole::Caption)
                    .muted(true),
                );
            }
            composite
        };

        // Section 4: Day-grouped Sessions List (canonical DS Card + KitButton rows + pagination & restore)
        let mut sessions_col = div().flex().flex_col().gap(s.gap_md());
        let mut has_more_in_any_bucket = false;
        let buckets = ["Today", "Yesterday", "This week", "Older"];
        for bucket in buckets {
            let all_matching: Vec<&&SessionInfo> = filtered_sessions
                .iter()
                .filter(|s| {
                    session_day_bucket(s.time.as_ref().and_then(|t| t.updated.or(t.created)), now_ms)
                        == bucket
                })
                .collect();
            if all_matching.is_empty() {
                continue;
            }
            if all_matching.len() > self.home_visible_per_bucket {
                has_more_in_any_bucket = true;
            }
            let matching = &all_matching[..all_matching.len().min(self.home_visible_per_bucket)];
            sessions_col = sessions_col.child(Eyebrow::new(
                a,
                format!("{bucket} ({})", all_matching.len()),
            ));
            let mut bucket_card = Card::new(a)
                .id(SharedString::from(format!("home-bucket-{bucket}")))
                .padding(CardPadding::Sm);
            for ses in matching {
                let sid = ses.id.clone();
                let sid_open = sid.clone();
                let sid_arch = sid.clone();
                let is_archived = self.home_show_archived
                    || ses.time.as_ref().and_then(|t| t.archived).is_some();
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
                let agent_name = ses.agent.as_deref().unwrap_or("build");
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
                let subtitle = [Some(proj.as_str()), ses.thread_group(), Some(agent_name), duration_label.as_deref()]
                    .into_iter().flatten().map(|label| truncate_chars(label, 24)).collect::<Vec<_>>().join(" · ");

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
                                    if !app.sessions.iter().any(|row| row.id == sid_open)
                                        && let Some(found) = app.home_search_results.iter().find(|row| row.id == sid_open)
                                    {
                                        app.sessions.push(found.clone());
                                    }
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
                        .child(if is_archived {
                            Button::new(
                                a,
                                SharedString::from(format!("home-restore-{sid}")),
                                "Restore",
                            )
                            .variant(ButtonVariant::Ghost)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |app, _, window, cx| {
                                app.restore_session(sid_arch.clone(), window, cx);
                            }))
                            .into_any_element()
                        } else {
                            icon_button(
                                a,
                                SharedString::from(format!("home-arch-{sid}")),
                                RcIcon::Trash,
                                "Archive session",
                                false,
                                false,
                                cx.listener(move |app, _, window, cx| {
                                    app.archive_session(sid_arch.clone(), window, cx);
                                }),
                            )
                            .into_any_element()
                        }),
                );
            }
            sessions_col = sessions_col.child(bucket_card);
        }
        if has_more_in_any_bucket {
            sessions_col = sessions_col.child(
                Button::new(a, "home-load-more-sessions", "Load more sessions")
                    .variant(ButtonVariant::Secondary)
                    .size(ControlSize::Sm)
                    .on_click(cx.listener(|app, _, _, cx| {
                        app.home_visible_per_bucket += 25;
                        cx.notify();
                    })),
            );
        }

        let has_filters = self.home_drilldown.is_some()
            || self.home_project_scope.is_some()
            || !search_query.is_empty();
        let sessions_body = if filtered_sessions.is_empty() {
            let title = if self.home_search_request.is_some() {
                "Searching session history…"
            } else if self.home_search_failed {
                "Could not search older sessions"
            } else {
                "No matching sessions"
            };
            let mut empty = EmptyState::new(a, "home-sessions-empty", title)
                .size(EmptyStateSize::Small)
                .description(if has_filters {
                    "Clear the active search query, project scope, or drilldown filter, or start a new session."
                } else {
                    "Start a new session or open a project folder to begin working with Redcode."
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
            .when(self.home_search_request.is_some(), |row| {
                row.child(Badge::new(a, "home-search-pending", "Searching…").tone(Tone::Info))
            })
            .when(self.home_search_failed, |row| {
                row.child(Badge::new(a, "home-search-offline", "Local results only").tone(Tone::Warning))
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
                    // Activity section (Period filter + KPIs + Daily Activity BarChart + Top Models BreakdownBar)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(s.gap_sm())
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(s.gap_sm())
                                    .child(Eyebrow::new(a, "Activity & Analytics"))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(s.gap_sm())
                                            .child(ghost_chip_dropdown(
                                                a,
                                                "home-scope-dd",
                                                None,
                                                Some(RcIcon::Folder),
                                                truncate_chars(&scope_label, 28),
                                                true,
                                                false,
                                                format!("Filter dashboard by project · {scope_label}"),
                                                Anchor::TopLeft,
                                                scope_actions,
                                            ))
                                            .when_some(wt_actions, |row, items| {
                                                let wt_lbl = self
                                                    .home_worktree_filter
                                                    .as_deref()
                                                    .map(|d| project_display_name(d, None))
                                                    .unwrap_or_else(|| "All worktrees".into());
                                                row.child(ghost_chip_dropdown(
                                                    a,
                                                    "home-wt-dd",
                                                    None,
                                                    Some(RcIcon::BranchOut),
                                                    truncate_chars(&wt_lbl, 28),
                                                    true,
                                                    false,
                                                    format!("Filter activity by worktree · {wt_lbl}"),
                                                    Anchor::TopRight,
                                                    items,
                                                ))
                                            })
                                            .child(period_toggle)
                                            .child(icon_button(
                                                a,
                                                "home-refresh-telemetry",
                                                RcIcon::Refresh,
                                                "Refresh Home analytics & telemetry",
                                                false,
                                                false,
                                                cx.listener(|app, _, window, cx| {
                                                    app.load_home_data(window, cx);
                                                }),
                                            )),
                                    ),
                            )
                            .child(activity_metrics)
                            .child(drill_row)
                            .when_some(activity_charts_panel, |col, panel| col.child(panel)),
                    )
                    // Runtime & Model Performance section (8 KPIs + Model Perf + Live CompositeChart)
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
                            .child(runtime_grid)
                            .when_some(perf_card, |col, card| col.child(card))
                            .child(resource_history_chart),
                    )
                    // Sessions section (Active / Archived toggle + Search + Paginated Day Buckets)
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
                                    .gap(s.gap_sm())
                                    .child(Eyebrow::new(
                                        a,
                                        format!("Sessions ({})", filtered_sessions.len()),
                                    ))
                                    .child(
                                        ToggleGroup::new(
                                            a,
                                            "home-archived-toggle",
                                            "Session archive filter",
                                            [
                                                ToggleOption::new("active", "Active"),
                                                ToggleOption::new("archived", "Archived"),
                                            ],
                                        )
                                        .value(if self.home_show_archived {
                                            "archived"
                                        } else {
                                            "active"
                                        })
                                        .on_change(cx.listener(|app, val: &SharedString, window, cx| {
                                            app.toggle_home_archived(
                                                val.as_ref() == "archived",
                                                window,
                                                cx,
                                            );
                                        })),
                                    ),
                            )
                            .child(search_row)
                            .child(sessions_body),
                    ),
            )
            .into_any_element()
    }
}
