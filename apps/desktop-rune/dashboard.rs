//! Redcode Home. One bounded snapshot per window. A hidden Home owns no polling loop.
#[path = "home_metrics.rs"]
mod home_metrics;
#[path = "insights.rs"]
mod insights;
#[path = "home_tokens.rs"]
mod tokens;

use super::list::{Group, HomeStatusSnap};
use crate::{App, Route};
use insights::{Activity, PERIODS, Runtime, Sample};
use opencode_kernel::Slot;
use opencode_kit::client::Server;
use opencode_kit::model::SessionInfo;
use opencode_ui::{palette::Pal, widgets};
use rune::time::Instant;
use rune::{Color, El, TextStyle, Tx, col, el, row, text};
use serde_json::Value;
use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokens::{BODY, CAPTION, GAP, HEADING, INSET, RADIUS};

pub(crate) static DASH: Slot<Dashboard> = Slot::new();
const SAMPLE: Duration = Duration::from_secs(5);
const ANALYTICS: Duration = Duration::from_secs(30);

#[derive(Default, PartialEq, Eq, Clone)]
enum Filter {
    #[default]
    All,
    Running,
    Attention,
    Model(String, String),
}

#[derive(Default)]
pub(crate) struct Dashboard {
    server: Option<Server>,
    scope: Option<(String, String)>,
    hidden: bool,
    period: Option<usize>,
    filter: Filter,
    charts: bool,
    details: bool,
    squares: bool,
    pending: Option<Arc<()>>,
    due: Option<Instant>,
    next_stats: Option<Instant>,
    history: VecDeque<Sample>,
    activity: Activity,
    runtime: Runtime,
}

fn read(s: &App) -> &Dashboard {
    s.kernel.slots.get(&DASH)
}
fn edit(s: &mut App) -> &mut Dashboard {
    s.kernel.slots.get_mut(&DASH)
}
fn same_server(a: &Server, b: &Server) -> bool {
    a.base == b.base && a.project_scope() == b.project_scope() && a.auth_header() == b.auth_header()
}
fn current(s: &App, d: &Dashboard) -> bool {
    s.live_server_ref()
        .zip(d.server.as_ref())
        .is_some_and(|(a, b)| same_server(a, b))
}
fn active(s: &App) -> bool {
    *s.route == Route::Home
        && !crate::shell::commands::redcode::agents_hub::shown(s)
        && !s.settings_open()
        && !s.project_navigation()
        && !crate::launch::waiting(s)
        && !crate::launch::offline(s)
        && crate::projects::home::server(s).as_str() == crate::servers::runtime::active(s).as_str()
        && s.live_server_ref().is_some()
}
pub(crate) fn visibility(s: &mut App, shown: bool, tx: &mut Tx) {
    edit(s).hidden = !shown;
    if shown {
        tx.wake_after(Duration::ZERO);
    }
}
fn scope(s: &App) -> Option<(String, String)> {
    s.home_selected()
        .map(|v| (v.id.clone(), v.directory.clone()))
}
fn stats_path(d: &Dashboard) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let (from, to) = home_metrics::bounds(PERIODS[d.period.unwrap_or(3)].0, now);
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    if let (Some(start), Some(end)) = (from, to) {
        query
            .append_pair("from", &start.to_string())
            .append_pair("to", &end.to_string());
    }
    if let Some((id, path)) = &d.scope {
        if !id.is_empty() && id != "global" {
            query.append_pair("project", id);
        } else {
            query.append_pair("worktree", path);
        }
    }
    let params = query.finish();
    if params.is_empty() {
        "/api/experimental/session/stats".into()
    } else {
        format!("/api/experimental/session/stats?{params}")
    }
}
fn get(server: &Server, path: &str) -> Value {
    server
        .get_within(path, Duration::from_secs(4))
        .unwrap_or(Value::Null)
}
fn clear_scope(d: &mut Dashboard) {
    d.pending = None;
    d.due = None;
    d.next_stats = None;
    d.activity = Activity::default();
    d.filter = Filter::All;
}

pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let d = read(s);
    if d.hidden || !active(s) {
        if d.due.is_some() || d.pending.is_some() {
            let d = edit(s);
            d.pending = None;
            d.due = None;
            d.next_stats = None;
        }
        return false;
    }
    let now = Instant::now();
    let changed = !current(s, d);
    if changed {
        let server = s.live_server_cloned();
        *edit(s) = Dashboard {
            server,
            ..Dashboard::default()
        };
    }
    let d = read(s);
    let project = scope(s);
    if d.scope != project {
        let d = edit(s);
        clear_scope(d);
        d.scope = project;
    }
    let d = read(s);
    if d.pending.is_some() {
        return changed;
    }
    if let Some(due) = d.due
        && due > now
    {
        tx.wake_after(due.saturating_duration_since(now));
        return changed;
    }
    let stats = d.next_stats.is_none_or(|t| now >= t).then(|| stats_path(d));
    let request = Arc::new(());
    edit(s).pending = Some(request.clone());
    // Read only. Host access is never established or renewed by visiting Home.
    s.job(move |server| {
        let resources = get(server, "/api/resources");
        let system = get(server, "/api/system");
        let sample = Sample::read(&resources, &system, procwatch::memory_usage().resident);
        let summary = stats.map(|path| {
            let activity = Activity::read(&get(server, &path));
            let runtime = Runtime::read(
                &get(server, "/api/performance"),
                &get(server, "/api/workers"),
                &get(server, "/api/harness"),
            );
            (activity, runtime)
        });
        Box::new(move |s, tx| {
            let d = read(s);
            if !d.pending.as_ref().is_some_and(|v| Arc::ptr_eq(v, &request)) {
                return;
            }
            if !current(s, d) || d.hidden || !active(s) || d.scope != scope(s) {
                edit(s).pending = None;
                tx.wake_after(Duration::ZERO);
                return;
            }
            let d = edit(s);
            sample.record(&mut d.history);
            if let Some((activity, runtime)) = summary {
                if let Filter::Model(provider, id) = &d.filter
                    && !activity
                        .models
                        .iter()
                        .any(|(p, m, _)| p == provider && m == id)
                {
                    d.filter = Filter::All
                }
                d.activity = activity;
                d.runtime = runtime;
                d.next_stats = Some(Instant::now() + ANALYTICS);
            }
            d.pending = None;
            d.due = Some(Instant::now() + SAMPLE);
            tx.wake_after(SAMPLE);
            tx.instant();
        })
    });
    true
}

fn accepts(f: &Filter, ses: &SessionInfo, snap: &HomeStatusSnap<'_>) -> bool {
    match f {
        Filter::All => true,
        Filter::Running => snap.marks(ses.id.as_str()).busy,
        Filter::Attention => snap.marks(ses.id.as_str()).attention,
        Filter::Model(p, m) => ses
            .model
            .as_ref()
            .is_some_and(|v| &v.provider == p && &v.id == m),
    }
}
pub(super) fn filtered(s: &App) -> bool {
    read(s).filter != Filter::All
}
fn count(n: Option<u64>) -> String {
    n.map(|n| n.to_string()).unwrap_or_else(|| "—".into())
}
fn quantity(n: Option<u64>, noun: &str) -> String {
    format!("{} {noun}{}", count(n), if n == Some(1) { "" } else { "s" })
}
fn bytes(n: Option<f64>) -> String {
    match n {
        Some(v) if v >= 1073741824.0 => format!("{:.1} GiB", v / 1073741824.0),
        Some(v) => format!("{:.0} MiB", v / 1048576.0),
        None => "—".into(),
    }
}
fn pct(n: Option<f64>) -> String {
    n.map(|v| format!("{v:.1}%")).unwrap_or_else(|| "—".into())
}
fn tone(p: &Pal, i: usize) -> Color {
    if p.forced {
        return if i == 5 || i == 6 { p.bg_base } else { p.text };
    }
    rune::color::hex(if p.dark {
        tokens::DARK[i]
    } else {
        tokens::LIGHT[i]
    })
    .unwrap_or(p.text)
}
fn line(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).lh((size * 1.36).ceil()))
        .color(color)
        .shrink()
        .truncate()
}
fn caption(p: &Pal, value: impl Into<String>) -> El {
    line(value, CAPTION, 470., tone(p, 8))
}
fn heading(p: &Pal, value: &str) -> El {
    line(value, HEADING, 620., p.text).grow(1.).min_w(0.)
}
fn button(
    p: &Pal,
    id: &str,
    name: impl Into<String>,
    selected: bool,
    press: impl Fn(&mut App, &mut Tx) + 'static,
) -> El {
    widgets::button(
        name.into(),
        if selected {
            rune_kit::ButtonVariant::Neutral
        } else {
            rune_kit::ButtonVariant::Ghost
        },
    )
    .on_press(press)
    .build(&opencode_ui::palette::kit(p))
    .key(format!("home-{id}"))
}
fn strip(p: &Pal, id: &str, items: &[(&str, String)], columns: usize) -> El {
    let mut strip = col()
        .key(id.to_owned())
        .w_full()
        .gap(1.)
        .radius(RADIUS)
        .fill(tone(p, 9))
        .clip_soft(0.);
    for (i, chunk) in items.chunks(columns).enumerate() {
        let mut r = row().key(format!("r{i}")).w_full().gap(1.);
        for (name, value) in chunk {
            let tile = col()
                .key((*name).to_owned())
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .px(GAP + 2.)
                .py(GAP)
                .gap(2.)
                .fill(tone(p, 5))
                .child(caption(p, *name))
                .child(line(value, HEADING, 620., tone(p, 7)));
            r = r.child(tile);
        }
        strip = strip.child(r);
    }
    strip
}
fn bars(p: &Pal, values: &[f64], i: usize, height: f32) -> El {
    let peak = values.iter().copied().fold(1., f64::max);
    let mut chart = row().w_full().gap(2.).h(height);
    // Sparse histories should still look like individual observations.
    let column_limit = if i == 0 { 22. } else { 10. };
    for (n, val) in values.iter().enumerate() {
        let size = (height * (*val / peak) as f32).clamp(1., height);
        chart = chart.child(
            col()
                .key(format!("b{n}"))
                .w(0.)
                .grow(1.)
                .max_w(column_limit)
                .h(height)
                .child(el().h(height - size))
                .child(el().w_full().h(size).radius(2.).fill(if *val > 0. {
                    tone(p, i)
                } else {
                    tone(p, 9)
                })),
        );
    }
    chart
}
fn charts(p: &Pal, d: &Dashboard) -> El {
    let data = &d.activity;
    let mut box_ = col()
        .key("home-activity-charts")
        .w_full()
        .gap(GAP)
        .px(INSET)
        .py(INSET)
        .radius(RADIUS)
        .fill(tone(p, 6));
    if let [(day, steps)] = data.daily.as_slice() {
        box_ = box_.child(caption(p, format!("Daily steps   ·   {day}   ·   {steps}")));
    } else if let (Some(first), Some(last)) = (data.daily.first(), data.daily.last()) {
        let values = data
            .daily
            .iter()
            .map(|(_, n)| *n as f64)
            .collect::<Vec<_>>();
        box_ = box_
            .child(caption(
                p,
                format!("Daily steps   ·   {}   –   {}", first.0, last.0),
            ))
            .child(bars(p, &values, 0, 48.));
    } else {
        box_ = box_.child(caption(p, "No daily activity for this period."));
    }
    if !data.models.is_empty() {
        box_ = box_.child(caption(
            p,
            "Top models   ·   Select to filter recent sessions",
        ));
        for (i, (provider, id, steps)) in data.models.iter().enumerate() {
            let filter = Filter::Model(provider.clone(), id.clone());
            let on = d.filter == filter;
            box_ = box_.child(
                button(
                    p,
                    &format!("model-{i}"),
                    format!(
                        "{provider} / {id}    ·    {}",
                        quantity(Some(*steps), "step")
                    ),
                    on,
                    move |s, tx| {
                        edit(s).filter = if on { Filter::All } else { filter.clone() };
                        tx.instant();
                    },
                )
                .w_full()
                .shrink()
                .min_w(0.),
            );
        }
    }
    box_
}

fn trend(p: &Pal, d: &Dashboard, i: usize) -> El {
    let points: Vec<_> = d
        .history
        .iter()
        .map(|a| [a.server, a.desktop, a.cpu][i])
        .collect();
    let peak = if i == 2 {
        100.
    } else {
        points.iter().flatten().copied().fold(1., f64::max)
    };
    let width = 144.;
    let step = width / 48.;
    let mut drawing = rune::Shape::new().view_box(width, 36.);
    let mut previous = None;
    for (n, val) in points.iter().enumerate() {
        let Some(v) = val else {
            previous = None;
            continue;
        };
        let x = (48 - points.len() + n) as f32 * step;
        let y = 34. - (v / peak) as f32 * 32.;
        let ink = tone(p, i + 1);
        if d.squares {
            for j in 0..9 {
                let top = 33. - j as f32 * 4.;
                if top + 1. >= y {
                    drawing = drawing.rect([x, top, 2.4, 2.4], ink);
                }
            }
        } else if let Some(last) = previous {
            drawing = drawing.stroke(vec![last, [x, y]], 1.7, ink);
        } else {
            drawing = drawing.rect([x, y, 2., 2.], ink);
        }
        previous = Some([x, y]);
    }
    el().w_full().h(36.).shape(drawing)
}

fn details(p: &Pal, d: &Dashboard, sample: Sample, cols: usize) -> El {
    let rt = &d.runtime;
    let ms = |n: Option<f64>| {
        n.map(|n| format!("{n:.0} ms"))
            .unwrap_or_else(|| "—".into())
    };
    let mut box_ = col().key("home-monitor").w_full().gap(GAP);
    box_ = box_.child(
        row()
            .w_full()
            .center_y()
            .child(caption(p, "Recent samples").grow(1.))
            .child(button(p, "lines", "Lines", !d.squares, |s, tx| {
                edit(s).squares = false;
                tx.instant();
            }))
            .child(button(p, "squares", "Squares", d.squares, |s, tx| {
                edit(s).squares = true;
                tx.instant();
            })),
    );
    if d.history.len() > 1 {
        let mut r = row().w_full().gap(GAP);
        for (i, name) in ["Server RAM", "Desktop RAM", "Host CPU"].iter().enumerate() {
            let values = d
                .history
                .iter()
                .filter_map(|a| [a.server, a.desktop, a.cpu][i])
                .collect::<Vec<_>>();
            let mut c = col()
                .w(0.)
                .grow(1.)
                .min_w(0.)
                .gap(GAP)
                .child(caption(p, *name));
            c = c.child(if !values.is_empty() {
                trend(p, d, i)
            } else {
                caption(p, "Waiting…")
            });
            r = r.child(c);
        }
        box_ = box_.child(r);
    }
    let workers = rt
        .workers
        .map(|(n, t)| format!("{n} / {t}"))
        .unwrap_or_else(|| "—".into());
    box_ = box_
        .child(strip(
            p,
            "home-clients",
            &[
                ("Clients", count(sample.clients)),
                ("Executions", count(sample.executions)),
                ("Workers", workers),
                (
                    "Agent runs",
                    rt.runs.map(|v| v.to_string()).unwrap_or_else(|| "—".into()),
                ),
            ],
            cols,
        ))
        .child(caption(
            p,
            home_metrics::client_summary(sample.clients, sample.client_kinds),
        ));
    if let (Some(used), Some(total)) = (sample.used, sample.total) {
        box_ = box_.child(caption(
            p,
            format!(
                "Host memory    {} of {}",
                bytes(Some(used)),
                bytes(Some(total))
            ),
        ));
    }
    let binding = match rt.runs {
        None => "Unavailable".into(),
        Some(_) => format!("{} bound", rt.bound),
    };
    box_ = box_.child(
        row()
            .w_full()
            .center_y()
            .child(line("Computer Use", BODY, 600., p.text).grow(1.))
            .child(caption(p, binding))
            .child(button(
                p,
                "agent-center",
                "Agents",
                false,
                crate::shell::commands::redcode::agents,
            )),
    );
    for (driver, host, state) in &rt.desktops {
        box_ = box_.child(caption(
            p,
            format!("{driver}    ·    {host}    ·    {state}"),
        ));
    }
    if rt.bound > rt.desktops.len() {
        box_ = box_.child(caption(
            p,
            quantity(Some((rt.bound - rt.desktops.len()) as u64), "other binding"),
        ))
    }
    box_.child(caption(
        p,
        format!(
            "Model performance   ·   24h    ·    {}    {}",
            quantity(rt.requests, "request"),
            quantity(rt.errors, "error")
        ),
    ))
    .child(strip(
        p,
        "home-performance",
        &[
            ("P50 latency", ms(rt.latency[0])),
            ("P95 latency", ms(rt.latency[1])),
            (
                "Tokens / s",
                rt.throughput
                    .map(|v| format!("{v:.1}"))
                    .unwrap_or_else(|| "—".into()),
            ),
        ],
        if cols == 2 { 1 } else { 3 },
    ))
}

pub(super) fn panel(
    s: &App,
    p: &Pal,
    width: f32,
    groups: &mut Vec<Group<'_>>,
    snap: &HomeStatusSnap<'_>,
) -> Option<El> {
    if !s.live() || !active(s) {
        return None;
    }
    let d = read(s);
    if !current(s, d) || d.scope != scope(s) {
        return Some(caption(p, "Loading activity…"));
    }
    let compact = width < 480.;
    let cols = if compact { 2 } else { 4 };
    let mut counts = [0usize; 3];
    let mut keep = |ses: &&SessionInfo| {
        counts[0] += 1;
        let marks = snap.marks(ses.id.as_str());
        counts[1] += usize::from(marks.busy);
        counts[2] += usize::from(marks.attention);
        accepts(&d.filter, ses, snap)
    };
    for g in groups.iter_mut() {
        g.rows.retain(&mut keep);
        for fold in &mut g.folds {
            fold.sessions.retain(&mut keep);
            if d.filter != Filter::All {
                fold.total = fold.sessions.len();
                fold.running = fold
                    .sessions
                    .iter()
                    .filter(|v| snap.marks(v.id.as_str()).busy)
                    .count();
            }
        }
        g.folds.retain(|f| !f.sessions.is_empty());
    }
    groups.retain(|g| !g.rows.is_empty() || !g.folds.is_empty());
    let mut root = col().w_full().key("redcode-dashboard").gap(GAP).pb(INSET);
    let mut top = row()
        .key("home-activity-header")
        .w_full()
        .center_y()
        .gap(GAP)
        .child(el().size(4., 18.).radius(2.).fill(tone(p, 0)))
        .child(heading(p, "Activity"));
    let mut periods = row().key("home-activity-periods").center_y();
    for (i, (_, label)) in PERIODS.iter().enumerate() {
        periods = periods.child(button(
            p,
            &format!("period-{i}"),
            *label,
            d.period.unwrap_or(3) == i,
            move |s, tx| {
                let d = edit(s);
                if d.period.unwrap_or(3) != i {
                    d.period = Some(i);
                    clear_scope(d);
                    tx.wake_after(Duration::ZERO);
                }
                tx.instant();
            },
        ));
    }
    if !compact {
        top = top.child(periods);
        periods = row();
    }
    top = top.child(button(
        p,
        "refresh-telemetry",
        if d.pending.is_some() {
            "Updating…"
        } else {
            "Refresh"
        },
        false,
        |s, tx| {
            let d = edit(s);
            if d.pending.is_none() {
                d.due = None;
                d.next_stats = None;
                tx.wake_after(Duration::ZERO);
                tx.instant();
            }
        },
    ));
    root = root.child(top);
    if compact {
        root = root.child(periods);
    }
    let a = &d.activity;
    root = root.child(strip(
        p,
        "home-activity-strip",
        &[
            ("Sessions", count(a.sessions)),
            ("Prompts", count(a.prompts)),
            ("Steps", count(a.steps)),
            (
                "Total spend",
                a.cost
                    .map(|v| format!("${v:.2}"))
                    .unwrap_or_else(|| "—".into()),
            ),
        ],
        cols,
    ));
    if a.sessions.is_none() && d.next_stats.is_some() {
        root = root.child(
            caption(p, "Activity unavailable. Refresh to retry.").key("home-activity-unavailable"),
        )
    }
    let toggle = button(
        p,
        "toggle-charts",
        if d.charts {
            "Hide charts"
        } else {
            "Show charts"
        },
        d.charts,
        |s, tx| {
            edit(s).charts = !read(s).charts;
            tx.instant();
        },
    );
    root = root.child(
        row()
            .key("home-activity-scope")
            .center_y()
            .w_full()
            .child(
                caption(
                    p,
                    if d.scope.is_some() {
                        "Selected project"
                    } else {
                        "All projects"
                    },
                )
                .grow(1.),
            )
            .child(toggle),
    );
    if d.charts {
        root = root.child(charts(p, d));
    }
    let sample = d.history.back().copied().unwrap_or_default();
    root = root.child(
        row()
            .key("home-runtime")
            .w_full()
            .center_y()
            .gap(GAP)
            .child(heading(p, "Memory & Hosts"))
            .child(button(
                p,
                "runtime-details",
                if d.details { "Less" } else { "Details" },
                d.details,
                |s, tx| {
                    edit(s).details = !read(s).details;
                    tx.instant();
                },
            )),
    );
    let ram = sample.used.zip(sample.total).map(|(u, t)| u / t * 100.);
    root = root.child(strip(
        p,
        "home-runtime-strip",
        &[
            ("Desktop", bytes(sample.desktop)),
            ("Server", bytes(sample.server)),
            ("Host RAM", pct(ram)),
            ("Host CPU", pct(sample.cpu)),
        ],
        cols,
    ));
    if !d.history.is_empty() && (sample.used.is_none() || sample.server.is_none()) {
        root = root.child(
            caption(p, "Some runtime measurements are unavailable.")
                .key("home-runtime-unavailable"),
        );
    }
    if d.details {
        root = root.child(details(p, d, sample, cols));
    }
    let mut filters = row().key("home-session-filters").center_y();
    for (i, (name, f)) in [
        ("All", Filter::All),
        ("Running", Filter::Running),
        ("Needs me", Filter::Attention),
    ]
    .into_iter()
    .enumerate()
    {
        filters = filters.child(button(
            p,
            &format!("filter-{i}"),
            format!("{name} {}", counts[i]),
            d.filter == f,
            move |s, tx| {
                edit(s).filter = f.clone();
                tx.instant();
            },
        ));
    }
    let mut sessions = row()
        .key("home-session-header")
        .center_y()
        .w_full()
        .pt(GAP)
        .child(heading(p, "Sessions"));
    if !compact {
        sessions = sessions.child(filters);
        filters = row();
    }
    root = root.child(sessions);
    if compact {
        root = root.child(filters);
    }
    if let Filter::Model(provider, id) = &d.filter {
        root = root.child(
            caption(
                p,
                format!("Model    {provider} / {id}    ·    Select All to clear"),
            )
            .key("home-model-filter"),
        );
    }
    Some(root)
}
