//! Per-window Agents destination. Retain filters and scope, never a background poller.
use super::*;
use crate::palette::Pal;
use rune::time::Instant;
use rune::{TextStyle, spacer};
#[path = "agents_view.rs"]
mod catalog;
#[path = "agents_charts.rs"]
mod charts;
#[path = "agents_fleet.rs"]
mod fleet;
#[path = "agents_forms.rs"]
mod forms;
#[path = "agents_history.rs"]
mod history;
#[path = "agents_operations.rs"]
pub(crate) mod operations;
#[path = "agent_plans.rs"]
mod plans;
#[path = "agents_workspace.rs"]
mod tools;
use operations::{Bulk, Trigger};
#[path = "agents_protocol.rs"]
mod protocol;
use catalog::AgentsView as View;
#[path = "agents_controls.rs"]
mod controls;
#[path = "agents_data.rs"]
mod data;
#[allow(dead_code)]
#[path = "../view/navigation_tokens.rs"]
mod kit;
use data::{Action, Entry, Report, Scope, Write};

struct Filter {
    text: TextEdit,
    limit: usize,
    attention: bool,
}
impl Default for Filter {
    fn default() -> Self {
        Self {
            text: TextEdit::new(""),
            limit: PAGE,
            attention: false,
        }
    }
}
struct Decision {
    operation: Write,
    target: String,
    fields: Vec<TextEdit>,
    draft: forms::Draft,
}
#[derive(Default)]
struct Hub {
    open: bool,
    hidden: bool,
    server: Option<Server>,
    section: View,
    scope: Option<Scope>,
    memory_worker: Option<String>,
    plan: Option<String>,
    login: Option<(String, String)>,
    choosing: Option<View>,
    filters: HashMap<View, Filter>,
    days: u32,
    limits: bool,
    other_usage_filter: Filter,
    bulk: operations::Selection,
    picking: bool,
    run_history: Option<(String, String)>,
    limit_target: Option<data::LimitKey>,
    squares: bool,
    split_usage: bool,
    spend_line: bool,
    resources: std::collections::VecDeque<history::Sample>,
    report: Report,
    ticket: Option<Arc<()>>,
    next: Option<Instant>,
    notice: String,
    decision: Option<Decision>,
    sending: bool,
    menu: bool,
}
static HUB: Slot<Hub> = Slot::new();
fn state(s: &App) -> &Hub {
    s.kernel.slots.get(&HUB)
}
fn change(s: &mut App) -> &mut Hub {
    s.kernel.slots.get_mut(&HUB)
}

pub(super) fn register(b: &mut KernelBuilder<App>) {
    b.register_slot(&HUB);
    b.add_command(
        CommandEntry::<App>::new("redcode.fleet", "Open Agents workspace", 43, enter)
            .section("navigation"),
    );
    b.add_visibility("redcode.fleet.visible", |s, shown, tx| {
        let h = change(s);
        h.hidden = !shown;
        if shown && h.open {
            h.next = Some(Instant::now());
            tx.wake_after(Duration::ZERO);
        }
    });
    b.schedule(
        crate::tick::stage::INGEST_SERVERS,
        "redcode.fleet.poll",
        |s, _, tx| {
            if !state(s).open {
                return false;
            }
            if s.route != crate::Route::Home || s.settings_open() || workspace::active(s) {
                leave(s);
                return false;
            }
            if !current(s) {
                let server = s.live_server_cloned();
                let h = change(s);
                *h = Hub {
                    open: true,
                    server,
                    hidden: h.hidden,
                    ..Default::default()
                };
                load_view(s, tx, true);
            }
            let h = state(s);
            if !h.hidden
                && h.ticket.is_none()
                && h.decision.is_none()
                && h.bulk.review.is_none()
                && dialog(s).is_none()
                && let Some(due) = h.next
            {
                if due <= Instant::now() {
                    load_view(s, tx, false);
                } else {
                    tx.wake_after(due.saturating_duration_since(Instant::now()));
                }
            }
            false
        },
    )
    .after("launch.poll");
}

fn current(s: &App) -> bool {
    match (state(s).server.as_ref(), s.live_server_ref()) {
        (Some(a), Some(b)) => same_server(a, b),
        (None, None) => true,
        _ => false,
    }
}
pub(crate) fn shown(s: &App) -> bool {
    state(s).open && s.route == crate::Route::Home && !s.settings_open()
}
pub(crate) fn leave(s: &mut App) {
    if !state(s).open {
        return;
    }
    let h = change(s);
    h.open = false;
    h.bulk = Default::default();
    h.picking = false;
    h.choosing = None;
    h.ticket = None;
    h.next = None;
    h.decision = None;
    h.sending = false;
    h.report = Report::default();
    h.notice.clear();
}
pub(crate) fn open_harnesses(s: &mut App, tx: &mut Tx) {
    enter_section(s, tx, Some(View::Harness));
}
pub(crate) fn enter(s: &mut App, tx: &mut Tx) {
    enter_section(s, tx, None);
}

fn enter_section(s: &mut App, tx: &mut Tx, initial: Option<View>) {
    if shown(s) {
        return;
    }
    let sid = s.active_session_id().map(str::to_owned);
    let selected = sid
        .as_deref()
        .and_then(|id| s.session(id))
        .map(|item| Scope {
            id: item.id.to_string(),
            title: item.title.to_string(),
            dir: item.directory.to_string(),
            project: item.project.as_str().to_owned(),
        });
    s.close_picker(false);
    s.go_home(tx);
    s.composer.focused = false;
    if !current(s) {
        let server = s.live_server_cloned();
        *change(s) = Hub {
            server,
            ..Default::default()
        };
    }
    let h = change(s);
    if let Some(section) = initial {
        h.section = section;
    }
    h.open = true;
    h.menu = false;
    if selected.is_some() {
        h.scope = selected;
    }
    load_view(s, tx, true);
}

fn usage_tab(h: &mut Hub, limits: bool) {
    if h.limits != limits {
        h.limits = limits;
        std::mem::swap(
            h.filters.entry(View::Usage).or_default(),
            &mut h.other_usage_filter,
        );
    }
    h.limit_target = None;
}

fn select(s: &mut App, section: View, tx: &mut Tx) {
    if state(s).sending {
        return;
    }
    let h = change(s);
    h.section = section;
    h.plan = None;
    h.bulk.review = None;
    if section != View::Sessions {
        h.picking = false;
        h.bulk = Default::default();
    }
    h.run_history = None;
    h.choosing = None;
    h.menu = false;
    h.decision = None;
    h.notice.clear();
    load_view(s, tx, true);
    tx.scroll_to_instant("agents-scroll", 0., 0.);
}

fn sign_in_status(h: &mut Hub, path: String, result: &Value, tx: &mut Tx) {
    let state = value(result, "state");
    if state == "pending" {
        let url = value(result, "url");
        if url.starts_with("https://") && !h.login.as_ref().is_some_and(|(_, u)| u == url) {
            crate::open_in::open_external(tx, url);
        }
        h.login = Some((path, url.to_owned()));
        let code = value(result, "code");
        h.notice = if code.is_empty() {
            "Waiting for agent sign-in…".into()
        } else {
            format!("Complete agent sign-in with code {code}")
        };
    } else {
        h.login = None;
        h.notice = if state == "complete" {
            "Agent sign-in completed.".into()
        } else {
            format!("Sign-in stopped. {}", clean(value(result, "detail")))
        };
    }
}

fn load_view(s: &mut App, tx: &mut Tx, reset: bool) {
    if !shown(s) || state(s).sending || !current(s) {
        return;
    }
    let h = change(s);
    if reset {
        h.report = Report::default();
    }
    h.filters.entry(h.section).or_default();
    h.next = None;
    tx.instant();
    if h.server.is_none() {
        h.notice = "Connect a server to view agent activity.".into();
        return;
    }
    let (section, scope, days) = (h.section, h.scope.clone(), h.days);
    let limits = h.limits;
    let history = h.run_history.clone();
    let worker = h.memory_worker.clone();
    let plan = h.plan.clone();
    let login = h
        .login
        .as_ref()
        .filter(|_| section == View::Harness)
        .map(|(path, _)| path.clone());
    let ticket = Arc::new(());
    h.ticket = Some(ticket.clone());
    let origin = h.server.clone().unwrap();
    s.job(move |server| {
        let status = login.filter(|_| same_server(&server, &origin)).map(|path| {
            let response = server.get_within(&path, Duration::from_secs(6)).ok();
            (path, response)
        });
        let report = if same_server(&server, &origin) {
            if let Some((session, id)) = history {
                data::run_history(&server, &session, &id)
            } else {
                data::read(
                    &server,
                    section,
                    scope.as_ref(),
                    days,
                    limits,
                    worker.as_deref(),
                    plan.as_deref(),
                )
            }
        } else {
            Report::default()
        };
        Box::new(move |s, tx| {
            if !accepts(s, &ticket) {
                return;
            }
            let h = change(s);
            h.ticket = None;
            if let Some((path, result)) = status {
                if let Some(result) = result {
                    sign_in_status(h, path, &result, tx);
                } else {
                    h.notice = "Sign-in status unavailable. Retrying…".into();
                }
            }
            if let Some(sample) = report.sample {
                h.resources.push_back(sample);
                while h.resources.len() > 48 {
                    h.resources.pop_front();
                }
            }
            h.report = report;
            if section == View::Harness
                && let Some((path, _)) = &h.login
            {
                h.report
                    .tools
                    .push(("Cancel sign-in", Action::Write(Write::cancel_login(path))));
            }
            if section == View::Usage
                && limits
                && let Some(target) = &h.limit_target
            {
                if let Some(index) = h
                    .report
                    .entries
                    .iter()
                    .position(|e| e.limit.as_ref() == Some(target))
                {
                    let mut selected = h.report.entries.remove(index);
                    selected.status = format!("Selected · {}", selected.status);
                    h.report.entries.insert(0, selected);
                } else if h.report.errors.is_empty() {
                    h.report.errors.push("Selected limit");
                }
            }
            if h.report.plan_idle {
                h.next = None;
                tx.instant();
                return;
            }
            let period = Duration::from_secs(match section {
                View::Hosts => 5,
                View::Servers if h.plan.is_some() => 3,
                View::Harness if h.login.is_some() => 2,
                View::Inbox | View::Harness | View::Sessions | View::Memory => 10,
                _ => 30,
            });
            h.next = Some(Instant::now() + period);
            tx.wake_after(period);
            tx.instant();
        })
    });
}

fn accepts(s: &App, ticket: &Arc<()>) -> bool {
    shown(s)
        && current(s)
        && state(s)
            .ticket
            .as_ref()
            .is_some_and(|t| Arc::ptr_eq(t, ticket))
}
fn ask(s: &mut App, operation: Write, target: String, tx: &mut Tx) {
    if state(s).sending || !current(s) {
        return;
    }
    let (fields, draft) = match &operation.question {
        Some(question) => (
            question
                .fields
                .iter()
                .map(|f| TextEdit::new(&f.initial()))
                .collect(),
            question.start(),
        ),
        None => (operation.inputs(), forms::Draft::default()),
    };
    let h = change(s);
    h.notice.clear();
    let target = if operation.is_plan() {
        plans::GUIDE.into()
    } else if h.section == View::Memory {
        format!(
            "{} · {target}",
            h.memory_worker.as_deref().unwrap_or("Server")
        )
    } else if operation.label == "Restore" {
        format!("{target} · Create a new checkout from this archive and run project setup.")
    } else if operation.label == "Download" {
        format!("{target} · Save to Downloads.")
    } else {
        target
    };
    h.decision = Some(Decision {
        operation,
        target,
        fields,
        draft,
    });
    tx.scroll_to_instant("agents-scroll", 0., 0.);
    tx.instant();
}
fn submit(s: &mut App, tx: &mut Tx) {
    if !shown(s) || !current(s) || state(s).sending {
        return;
    }
    let Some(origin) = s.live_server_cloned() else {
        return;
    };
    let Some(d) = &state(s).decision else { return };
    let args: Vec<&str> = d
        .fields
        .iter()
        .map(|f| {
            if d.operation.editor.is_some() {
                &*f.text
            } else {
                f.text.trim()
            }
        })
        .collect();
    let request = match d.operation.request(&args, &d.draft) {
        Ok(r) => r,
        Err(reason) => {
            change(s).notice = reason;
            tx.scroll_to_instant("agents-scroll", 0., 0.);
            tx.instant();
            return;
        }
    };
    let ticket = Arc::new(());
    let h = change(s);
    h.sending = true;
    h.ticket = Some(ticket.clone());
    h.notice.clear();
    s.job(move |server| {
        let result = same_server(&server, &origin)
            .then(|| request.send(&server))
            .flatten();
        Box::new(move |s, tx| {
            if !accepts(s, &ticket) {
                return;
            }
            let h = change(s);
            h.ticket = None;
            h.sending = false;
            if let Some(result) = result {
                h.decision = None;
                if request.path == "/api/worktree/inspect" || request.path.ends_with("/collect") {
                    h.report = if h.section == View::Worktrees {
                        data::review(&result, &request, h.scope.as_ref())
                    } else {
                        data::artifact(&result, &request)
                    };
                    h.next = None;
                    h.filters.insert(h.section, Filter::default());
                    tx.instant();
                    return;
                }
                if request.path.starts_with("/api/workers/plans") {
                    h.plan=result["id"].as_str().filter(|id| operations::id_ok(id)).map(str::to_owned);
                    h.filters.remove(&View::Servers);
                    h.report=Report::default();
                    tx.scroll_to_instant("agents-scroll",0.,0.);
                }
                h.notice = data::outcome(&result);
                if request.path.starts_with("/api/harness/") && request.path.ends_with("/login") {
                    if request.method=="DELETE" {
                        h.login=None;
                        h.notice="Sign-in cancelled.".into();
                    } else {
                        sign_in_status(h,request.path.clone(),&result,tx);
                    }
                }
                load_view(s, tx, false);
            } else {
                h.notice = if request.path.starts_with("/api/workers/plans"){
                    "Plan request failed. Refresh and check the selected revision, workers and checkout.".into()
                }else if request.editor.is_some(){
                    "Recipe not saved. Check the revision and stop active environments before retrying.".into()
                }else if request.method=="GET"{
                    "Download failed. Check the capture and Downloads folder.".into()
                }else{"Action not confirmed. Check the current state before retrying.".into()};
                tx.instant();
            }
        })
    });
}
fn act(s: &mut App, action: Action, target: String, tx: &mut Tx) {
    if !shown(s) || state(s).sending || !current(s) {
        return;
    }
    match action {
        Action::History(session, id) => {
            let h = change(s);
            h.run_history = Some((session, id));
            h.notice.clear();
            load_view(s, tx, true);
            tx.scroll_to_instant("agents-scroll", 0., 0.);
        }
        Action::Limit(target) => {
            let h = change(s);
            usage_tab(h, true);
            h.limit_target = Some(target);
            h.filters.insert(View::Usage, Filter::default());
            select(s, View::Usage, tx);
        }
        Action::Open(id) => {
            leave(s);
            s.open(&id, tx);
        }
        Action::Choose => {
            let section = state(s).section;
            select(s, View::Sessions, tx);
            change(s).choosing = Some(section);
        }
        Action::Scope(scope) => {
            let section = state(s).choosing.unwrap_or(View::Tasks);
            change(s).scope = Some(scope);
            select(s, section, tx);
        }
        Action::Inspect(run) => super::open_at(s, Mode::Agents, Some(run), tx),
        Action::Write(op) => ask(s, op, target, tx),
        Action::Plan(id) => {
            let h = change(s);
            h.plan = Some(id);
            h.filters.remove(&View::Servers);
            h.notice.clear();
            load_view(s, tx, true);
            tx.scroll_to_instant("agents-scroll", 0., 0.);
        }
        Action::Memory(worker) => {
            let h = change(s);
            h.memory_worker = worker;
            h.filters.remove(&View::Memory);
            select(s, View::Memory, tx);
        }
        Action::View(v) => select(s, v, tx),
        Action::Automations => {
            leave(s);
            crate::automations::toggle(s, tx);
        }
        Action::Draft(dir) => {
            leave(s);
            s.new_session_in(&dir, tx);
        }
        Action::Servers => {
            leave(s);
            s.open_settings_at(crate::settings::pages::Page::Servers);
            tx.instant();
        }
        Action::Queue => super::open(s, Mode::Queue, tx),
        Action::Command => super::agents(s, tx),
        Action::Activity => {
            super::agents(s, tx);
            devices::all_runs(s, tx);
        }
        Action::Browser => workspace::open(s, tx),
    }
}

pub(crate) fn body(s: &App, cx: &mut Cx<App>, p: &Pal) -> El {
    let width = cx.layout_size("panel-body").map_or(900., |[w, _]| w);
    controls::render(s, p, width)
}
