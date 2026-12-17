//! Native Redcode commands. Network work stays in the window's server job queue.
//! Each open dialog owns its request token. Late replies cannot switch projects or
//! replace a more recent search, and decisions are never sent by a read or retry.
#[path = "agent_batch.rs"]
mod agent_batch;
#[path = "agents.rs"]
pub(crate) mod agents_hub;
#[path = "browser_tabs.rs"]
mod browser_tabs;
#[path = "computer_use.rs"]
mod computer_use;
#[path = "devices.rs"]
mod devices;
#[path = "operations.rs"]
mod operations;
#[path = "rename.rs"]
mod rename;
#[path = "workspace.rs"]
pub(crate) mod workspace;
#[path = "reasoning_setup.rs"]
mod reasoning_setup;
#[path = "turn_settings.rs"]
mod turn_settings;
use crate::App;
use crate::pickers::PickerHost as _;
use opencode_kernel::{AppOverlays, CommandEntry, KernelBuilder, OverlayRegistration, Slot};
use opencode_kit::client::Server;
use opencode_ui::{
    dialog as dlg,
    scroller::{Bar, scroller},
    widgets,
};
use rune::{Cx, El, Key, KeyEvent, TextEdit, Tx, col, row, text};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc, time::Duration};

const ID: &str = "redcode.workbench";
const SEARCH: &str = "redcode-search";
const PAGE: usize = 20;
static OPEN: Slot<Option<Dialog>> = Slot::new();

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Turns,
    Queue,
    Rename,
    Drafts,
    Agents,
    Files,
    Text,
    Symbols,
    Outline,
    Problems,
}

impl Mode {
    fn tool(self) -> bool {
        matches!(self, Self::Queue | Self::Rename | Self::Drafts)
    }
    fn title(self) -> &'static str {
        match self {
            Self::Turns => "Composer settings · S1/S2 and follow-ups",
            Self::Agents => "Agent Command Center",
            Self::Queue => "Queue for multiple agents",
            Self::Rename => "Rename symbol across files",
            Self::Drafts => "Rename drafts",
            Self::Files => "Find workspace files",
            Self::Text => "Find text in saved files",
            Self::Symbols => "Find workspace symbols",
            Self::Outline => "Show file outline",
            Self::Problems => "Show file problems",
        }
    }
    fn kind(self) -> &'static str {
        match self {
            Self::Turns => "turns",
            Self::Agents => "agents",
            Self::Queue | Self::Rename | Self::Drafts => unreachable!(),
            Self::Files => "files",
            Self::Text => "text",
            Self::Symbols => "symbols",
            Self::Outline => "outline",
            Self::Problems => "problems",
        }
    }
    fn needs_file(self) -> bool {
        matches!(self, Self::Outline | Self::Problems)
    }
}

#[derive(Clone)]
enum Action {
    Turn(turn_settings::Choice),
    Device(devices::Action),
    Tool(operations::Pick),
    File(String, u32),
    Session(String),
    Runs,
    Inspect(String),
    Confirm(String, String, Value),
    Answer(String, Value),
    Question(String, Value, usize, Value),
    Info,
}

struct Item {
    status: Option<&'static str>,
    name: String,
    hint: String,
    action: Action,
}
fn item(name: impl Into<String>, hint: impl Into<String>, action: Action) -> Item {
    Item {
        status: None,
        name: name.into(),
        hint: hint.into(),
        action,
    }
}

struct Dialog {
    devices: bool,
    expanded: bool,
    timeline: Option<computer_use::Filter>,
    revision: String,
    due: Option<rune::time::Instant>,
    hidden: bool,
    panel: operations::Panel,
    server: Server,
    session: Option<String>,
    mode: Mode,
    input: TextEdit,
    request: Arc<()>,
    items: Vec<Item>,
    selected: usize,
    busy: bool,
    dirty: bool,
    note: String,
    notice: Option<devices::Notice>,
    run: Option<String>,
    question: Option<(String, Value, usize, Value)>,
}

fn dialog(s: &App) -> Option<&Dialog> {
    s.kernel.slots.get(&OPEN).as_ref()
}
fn edit(s: &mut App) -> Option<&mut Dialog> {
    s.kernel.slots.get_mut(&OPEN).as_mut()
}

pub(crate) fn same_server(srv: &Server, other: &Server) -> bool {
    srv.base == other.base
        && srv.project_scope() == other.project_scope()
        && srv.auth_header() == other.auth_header()
}

impl Dialog {
    fn current(&self, s: &App) -> bool {
        s.live_server_ref()
            .is_some_and(|srv| same_server(srv, &self.server))
            && (matches!(self.mode, Mode::Agents | Mode::Queue)
                || self.session.as_deref() == s.active_session_id())
    }
    fn visible(&self) -> Vec<usize> {
        let filter = self.mode == Mode::Agents
            && self.timeline.is_none()
            && !self.devices
            && self.question.is_none()
            && self.run.is_none()
            || self.mode == Mode::Turns
            || self.mode == Mode::Queue && operations::filters(self);
        let query = self.input.text.trim().to_lowercase();
        self.items
            .iter()
            .enumerate()
            .filter_map(|(n, row)| {
                if filter && !query.is_empty() {
                    let hay = format!("{} {}", row.name, row.hint).to_lowercase();
                    if !query.split_whitespace().all(|word| hay.contains(word)) {
                        return None;
                    }
                }
                Some(n)
            })
            .collect()
    }
    fn replace(&mut self, items: Vec<Item>, note: impl Into<String>) {
        self.items = items;
        self.note = note.into();
        self.notice = None;
        self.selected = 0;
        self.busy = false;
        self.dirty = false;
    }
}

pub(super) fn register(b: &mut KernelBuilder<App>) {
    b.register_slot(&OPEN);
    workspace::register(b);
    agents_hub::register(b);
    b.add_visibility("redcode.runs.shown", |s, shown, tx| {
        if let Some(d) = edit(s) {
            d.hidden = !shown;
            if shown {
                tx.wake_after(Duration::ZERO);
            }
        }
    });
    b.schedule(
        crate::tick::stage::INGEST_SERVERS,
        "redcode.runs.poll",
        |s, _, tx| devices::poll(s, tx),
    )
    .after("launch.poll");
    b.register_slot(&operations::STORES);
    for (id, mode, order) in [
        ("redcode.turns", Mode::Turns, 42),
        ("redcode.agents", Mode::Agents, 31),
        ("redcode.files", Mode::Files, 32),
        ("redcode.text", Mode::Text, 33),
        ("redcode.symbols", Mode::Symbols, 34),
        ("redcode.outline", Mode::Outline, 36),
        ("redcode.problems", Mode::Problems, 37),
        ("redcode.queue", Mode::Queue, 38),
        ("redcode.rename", Mode::Rename, 39),
        ("redcode.drafts", Mode::Drafts, 41),
    ] {
        // Command callbacks are function pointers, so keep the binding explicit.
        let run: fn(&mut App, &mut Tx) = match mode {
            Mode::Turns => composer_settings,
            Mode::Agents => |s, tx| open(s, Mode::Agents, tx),
            Mode::Queue => |s, tx| open(s, Mode::Queue, tx),
            Mode::Rename => |s, tx| open(s, Mode::Rename, tx),
            Mode::Drafts => |s, tx| open(s, Mode::Drafts, tx),
            Mode::Files => |s, tx| open(s, Mode::Files, tx),
            Mode::Text => |s, tx| open(s, Mode::Text, tx),
            Mode::Symbols => |s, tx| open(s, Mode::Symbols, tx),
            Mode::Outline => |s, tx| open(s, Mode::Outline, tx),
            Mode::Problems => |s, tx| open(s, Mode::Problems, tx),
        };
        let cmd = CommandEntry::<App>::new(id, mode.title(), order, run).section("navigation");
        let cmd = match mode {
            Mode::Agents => cmd
                .slash("agents-center")
                .when(|s| s.live_server_ref().is_some()),
            Mode::Queue | Mode::Turns => cmd.when(|s| s.live_server_ref().is_some()),
            Mode::Rename => cmd.keybind("f2").when(|s| {
                s.live_server_ref().is_some()
                    && s.active_file_tab().is_some_and(|(_, p)| p.is_some())
            }),
            Mode::Outline | Mode::Problems => {
                cmd.when(|s| s.active_file_tab().is_some_and(|(_, file)| file.is_some()))
            }
            _ => cmd.when(|s| s.active_session_id().is_some() && s.live_server_ref().is_some()),
        };
        b.add_command(cmd);
    }
    b.register_overlay(
        OverlayRegistration::<App>::new(ID)
            .with_render(crate::overlays::layer::DIALOG, render)
            .with_key(key)
            .with_dismiss(close),
    );
}

pub(crate) fn composer_settings(s:&mut App,tx:&mut Tx) {
    open(s, Mode::Turns, tx)
}

pub(crate) fn agents(s: &mut App, tx: &mut Tx) {
    open(s, Mode::Agents, tx)
}

pub(crate) fn agents_open(s: &App) -> bool {
    agents_hub::shown(s) || dialog(s).is_some_and(|d| d.mode == Mode::Agents)
}

fn open(s: &mut App, mode: Mode, tx: &mut Tx) {
    open_at(s, mode, None, tx)
}

fn open_at(s: &mut App, mode: Mode, run: Option<String>, tx: &mut Tx) {
    let Some(server) = s.live_server_cloned() else {
        return;
    };
    if dialog(s).is_some() {
        close(s, tx);
    }
    s.close_picker(false);
    s.composer.focused = false;
    let mut input = TextEdit::new("");
    input.focused = true;
    let session = s.active_session_id().map(str::to_owned);
    *s.kernel.slots.get_mut(&OPEN) = Some(Dialog {
        devices: false,
        expanded: false,
        timeline: None,
        revision: String::new(),
        due: None,
        hidden: false,
        panel: Default::default(),
        server,
        mode,
        session,
        input,
        request: Arc::new(()),
        items: Vec::new(),
        selected: 0,
        busy: false,
        dirty: false,
        note: String::new(),
        notice: None,
        run,
        question: None,
    });
    s.on_overlay_opened(ID, tx.focused().map(str::to_owned));
    tx.focus(SEARCH, true);
    if mode.tool() {
        operations::start(s, tx)
    } else {
        load(s, tx)
    }
}

fn close(s: &mut App, tx: &mut Tx) {
    if s.kernel.slots.get_mut(&OPEN).take().is_some() {
        s.on_overlay_closed(ID);
        if crate::auto_focus_composer(tx) {
            s.composer.focused = s.has_composer() && !s.settings_open();
        }
        tx.instant();
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        && id != "."
        && id != ".."
}

fn value<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

fn runs(v: &Value) -> Vec<Item> {
    let by_id: HashMap<_, _> = list(v, "activity")
        .iter()
        .map(|a| (value(a, "runID"), a))
        .collect();
    let mut parents = std::collections::HashSet::new();
    let mut shortcuts = Vec::new();
    let mut items: Vec<Item> = list(v, "runs")
        .iter()
        .filter_map(|run| {
            let id = value(run, "id");
            if !valid_id(id) {
                return None;
            }
            let a = by_id.get(id).copied().unwrap_or(&Value::Null);
            let parent = value(a, "parentSessionID");
            if valid_id(parent) && parents.insert(parent) {
                shortcuts.push(item(
                    "Open parent session",
                    parent,
                    Action::Session(parent.into()),
                ));
            }
            let state = value(run, "state");
            let waiting = a["requests"].as_u64().unwrap_or(0);
            let model = run["effectiveModel"]
                .as_str()
                .or(run["model"].as_str())
                .unwrap_or("");
            let mut name = format!("{} · {state}", value(run, "driver"));
            if waiting > 0 {
                name.push_str(&format!(" · {waiting} pending"))
            }
            if let Some(q) = run["queued"].as_u64().filter(|&n| n > 0) {
                name.push_str(&format!(" · {q} queued"))
            }
            if a["working"] == true {
                name.push_str(" · working")
            }
            let hint = format!(
                "{model}  {}  {}  {id}  {}",
                value(run, "directory"),
                value(run, "host"),
                value(a, "parentSessionID")
            );
            Some(item(name, hint, Action::Inspect(id.to_owned())))
        })
        .collect();
    items.extend(shortcuts);
    items
}

fn details(run: &str, v: &Value) -> Vec<Item> {
    let mut rows = vec![item("All runs", "", Action::Runs)];
    if v["run"]["id"] != run {
        return rows;
    }
    if let Some(binding) = computer_use::Binding::read(&v["run"]) {
        rows.push(item(
            "Revoke Computer Use",
            format!("Host · {}", binding.host),
            Action::Device(devices::Action::Revoke(binding, false)),
        ));
    }
    rows.push(item(
        "Tool activity",
        "Desktop, browser and other calls",
        Action::Device(devices::Action::Timeline(computer_use::Filter::All)),
    ));
    for req in list(v, "requests") {
        let Some(id) = req["id"].as_str().filter(|id| !id.is_empty()) else {
            continue;
        };
        let title = value(req, "title");
        let detail = value(req, "detail");
        rows.push(item(title, detail, Action::Info));
        let confirm = |label: &str, allow: bool, session: bool| {
            let mut body = json!({"request": id, "allow": allow, "answers": {}});
            if session {
                body["session"] = json!(true);
            }
            item(
                label,
                title,
                Action::Confirm(run.into(), format!("{label} · {title}\n{detail}"), body),
            )
        };
        match value(req, "kind") {
            "permission" | "plan" => {
                rows.push(confirm(
                    if req["kind"] == "plan" {
                        "Approve plan"
                    } else {
                        "Allow once"
                    },
                    true,
                    false,
                ));
                if req["session"] == true {
                    rows.push(confirm("Allow for this session", true, true));
                }
            }
            "question" if !list(req, "questions").is_empty() => rows.push(item(
                "Answer questions",
                title,
                Action::Question(run.into(), req.clone(), 0, json!({})),
            )),
            _ => {}
        }
        rows.push(confirm("Decline", false, false));
    }
    for event in list(v, "events").iter().rev() {
        rows.push(item(
            value(event, "kind"),
            value(event, "text"),
            Action::Info,
        ));
    }
    rows
}

fn targets(v: &Value) -> Vec<Item> {
    list(v, "items")
        .iter()
        .filter_map(|hit| {
            let path = value(hit, "path");
            if path.contains([':', '\\'])
                || path.chars().any(char::is_control)
                || path.split('/').any(|p| matches!(p, "" | "." | ".."))
            {
                return None;
            }
            let line = u32::try_from(hit["line"].as_u64()?)
                .ok()
                .filter(|n| *n > 0)?;
            let loc = format!("{path}:{line}");
            let label = value(hit, "label").trim();
            let go = Action::File(path.into(), line);
            Some(if label.is_empty() {
                item(loc, "", go)
            } else {
                item(label, loc, go)
            })
        })
        .collect()
}

fn load(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if !d.current(s) {
        return close(s, tx);
    }
    let mode = d.mode;
    if mode == Mode::Turns {
        return turn_settings::run(s,turn_settings::Choice::Back,tx);
    }
    let run = d.run.clone();
    if d.devices {
        return devices::load_host(s, tx, None);
    }
    if d.timeline.is_some() {
        let d = edit(s).unwrap();
        d.request = Arc::new(());
        d.revision.clear();
        d.due = Some(rune::time::Instant::now());
        d.replace(vec![], "Connecting to tool activity…");
        tx.wake_after(Duration::ZERO);
        tx.instant();
        return;
    }
    let query = d.input.text.trim().to_owned();
    let mut body = None;
    let path = if mode == Mode::Agents {
        run.as_ref().map_or_else(
            || "/api/harness".to_owned(),
            |id| format!("/api/harness/runs/{id}"),
        )
    } else {
        let Some(session) = d.session.as_deref().and_then(|id| s.session(id)) else {
            edit(s).unwrap().replace(vec![], "Open a session first.");
            return;
        };
        let mut search = json!({"kind":mode.kind(),"query":query});
        if mode.needs_file() {
            let Some((sid, Some(file))) = s.active_file_tab() else {
                edit(s)
                    .unwrap()
                    .replace(vec![], "Open a source file first.");
                return;
            };
            if Some(sid) != d.session {
                return close(s, tx);
            }
            search["path"] = json!(file);
        }
        let location = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("location[directory]", &session.directory)
            .finish();
        body = Some(search);
        format!("/api/experimental/fs/editor-search?{location}")
    };
    let token = Arc::new(());
    let d = edit(s).unwrap();
    d.request = token.clone();
    d.replace(vec![], "Loading…");
    d.busy = true;
    s.job(move |server| {
        let result = match body {
            Some(search) => server.write("POST", &path, Some(search)),
            None => server.get_within(&path, Duration::from_secs(15)),
        };
        Box::new(move |s, tx| {
            let Some(d) = dialog(s) else { return };
            if !Arc::ptr_eq(&token, &d.request) {
                return;
            }
            if !d.current(s) {
                return close(s, tx);
            }
            let d = edit(s).unwrap();
            tx.instant();
            let Ok(data) = result else {
                d.replace(vec![], "Could not load results. Refresh to try again.");
                return;
            };
            if mode == Mode::Agents {
                if let Some(run) = run {
                    let mut items = details(&run, &data);
                    if let Some(parent) = data["run"]["parentSessionID"]
                        .as_str()
                        .filter(|id| valid_id(id))
                    {
                        items.insert(
                            1,
                            item(
                                "Open parent session",
                                parent,
                                Action::Session(parent.into()),
                            ),
                        );
                    }
                    d.replace(
                        items,
                        format!("{} · {}", value(&data["run"], "driver"), run),
                    );
                } else {
                    let items = runs(&data);
                    let count = list(&data, "runs").len();
                    d.replace(
                        items,
                        format!("{count} runs · Select a run to review requests and activity"),
                    );
                }
            } else {
                let data = &data["data"];
                let note = match value(data, "status") {
                    "no-server" => "No language server is connected for this file or project.",
                    "ready" if data["truncated"] == true => "Results limited. Refine your search.",
                    "ready" if mode == Mode::Text && query.is_empty() => {
                        "Enter text to search saved files."
                    }
                    "ready" => "Select a result to open the file.",
                    _ => "Search is unavailable for this workspace.",
                };
                d.replace(targets(data), note);
            }
        })
    });
    tx.instant();
}

fn submit(s: &mut App, run: String, body: Value, tx: &mut Tx) {
    if !s.can_write()
        || !dialog(s).is_some_and(|d| d.current(s) && !d.busy && d.run.as_ref() == Some(&run))
    {
        return;
    }
    let token = Arc::new(());
    let d = edit(s).unwrap();
    d.request = token.clone();
    d.replace(vec![], "Sending decision…");
    d.busy = true;
    s.job(move |server| {
        let sent = server
            .write(
                "POST",
                &format!("/api/harness/runs/{run}/answer"),
                Some(body),
            )
            .is_ok();
        Box::new(move |s, tx| {
            if !dialog(s).is_some_and(|d| Arc::ptr_eq(&token, &d.request)) {
                return;
            }
            if sent {
                load(s, tx);
            } else {
                edit(s).unwrap().replace(
                    vec![],
                    "Decision not confirmed. Refresh to check its status.",
                );
                tx.instant();
            }
        })
    });
    tx.instant();
}

fn activate(s: &mut App, index: usize, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if !d.current(s) {
        return close(s, tx);
    }
    if d.busy {
        return;
    }
    let Some(entry) = d.items.get(index) else {
        return;
    };
    let action = entry.action.clone();
    let d = edit(s).unwrap();
    tx.instant();
    match action {
        Action::Turn(choice) => turn_settings::run(s,choice,tx),
        Action::Device(op) => devices::activate(s, op, tx),
        Action::Tool(pick) => operations::pick(s, pick, tx),
        Action::File(path, line) => {
            close(s, tx);
            s.open_workspace_file_at(&path, false, Some((line, line)), tx);
        }
        Action::Session(id) => {
            close(s, tx);
            s.open(&id, tx);
        }
        Action::Runs | Action::Inspect(_) => {
            d.devices = false;
            d.timeline = None;
            d.run = if let Action::Inspect(run) = action {
                Some(run)
            } else {
                None
            };
            d.input = TextEdit::new("");
            d.input.focused = d.run.is_none();
            d.question = None;
            if d.run.is_none() {
                tx.focus(SEARCH, true);
            }
            load(s, tx);
        }
        Action::Confirm(run, label, body) => {
            d.question = None;
            d.input = TextEdit::new("");
            d.replace(
                vec![
                    item("Cancel", "Return to the run", Action::Inspect(run.clone())),
                    item("Confirm decision", label, Action::Answer(run, body)),
                ],
                "Review the request before confirming.",
            );
        }
        Action::Answer(run, body) => submit(s, run, body, tx),
        Action::Question(run, req, n, answers) => {
            let Some(q) = list(&req, "questions").get(n) else {
                return;
            };
            d.input = TextEdit::new("");
            d.input.focused = true;
            let options = list(q, "options")
                .iter()
                .filter_map(Value::as_str)
                .map(|v| item(v, "Use answer", Action::Info))
                .collect();
            d.replace(options, value(q, "text"));
            d.question = Some((run, req, n, answers));
            tx.focus(SEARCH, true);
        }
        Action::Info if d.question.is_some() => {
            let choice = d.items[index].name.clone();
            d.input = TextEdit::new(&choice);
            d.input.focused = true;
            tx.focus(SEARCH, true);
        }
        Action::Info => {}
    }
}

fn next_answer(d: &mut Dialog, tx: &mut Tx) {
    if d.input.text.trim().is_empty() {
        return;
    }
    let Some((run, req, n, mut answers)) = d.question.take() else {
        return;
    };
    let questions = list(&req, "questions");
    let id = value(&questions[n], "id");
    if id.is_empty() {
        return;
    }
    answers[id] = json!(d.input.text.trim());
    let cancel = item("Cancel", "Return to the run", Action::Inspect(run.clone()));
    let next = if n + 1 < questions.len() {
        item(
            "Next question",
            value(&questions[n + 1], "text").to_owned(),
            Action::Question(run, req, n + 1, answers),
        )
    } else {
        let review = questions
            .iter()
            .map(|q| format!("{}  {}", value(q, "text"), value(&answers, value(q, "id"))))
            .collect::<Vec<_>>()
            .join("\n");
        item(
            "Submit answers",
            review,
            Action::Answer(
                run,
                json!({"request":req["id"],"allow":true,"answers":answers}),
            ),
        )
    };
    d.input = TextEdit::new("");
    d.replace(vec![cancel, next], "Review your answer.");
    d.selected = 1;
    tx.instant();
}

fn key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key == Key::Enter && dialog(s).is_some_and(|d| d.mode.tool()) && operations::enter(s, tx)
    {
        return true;
    }
    let Some(d) = edit(s) else { return false };
    match ev.key {
        Key::Escape => close(s, tx),
        Key::Enter if d.question.is_some() => next_answer(d, tx),
        Key::Enter if d.dirty => load(s, tx),
        Key::Enter => {
            if let Some(index) = d.visible().get(d.selected) {
                activate(s, *index, tx)
            }
        }
        Key::Down | Key::Up if d.question.is_none() => {
            let n = d.visible().len();
            if n > 0 {
                d.selected = if ev.key == Key::Down {
                    (d.selected + 1) % n
                } else {
                    (d.selected + n - 1) % n
                };
                tx.instant();
            }
        }
        _ => return false,
    }
    true
}

fn render(s: &App, cx: &mut Cx<App>) -> Vec<El> {
    let Some(d) = dialog(s) else {
        return Vec::new();
    };
    let p = &crate::palette::pal(s.dark(cx));
    let win = widgets::dialog_window(cx, s.effective_zoom());
    let size = dlg::DialogSize::Large;
    let title = d.mode.title();
    let mut top = row().w_full().center_y().gap(8.0).child(
        text(title)
            .font(dlg::TITLE)
            .color(p.text)
            .grow(1.0)
            .shrink()
            .truncate(),
    );
    let control = |label: &'static str| widgets::button(label, rune_kit::ButtonVariant::Ghost);
    if d.question.is_some() {
        top = top.child(
            control("Continue")
                .on_press(|s: &mut App, tx: &mut Tx| {
                    if let Some(d) = edit(s) {
                        next_answer(d, tx)
                    }
                })
                .build(&opencode_ui::palette::kit(p))
                .key("redcode-continue"),
        );
    } else if !d.busy && !d.mode.tool() {
        if d.mode == Mode::Agents {
            top = top
                .child(
                    control(if d.devices { "Runs" } else { "Computer Use" })
                        .on_press(devices::toggle)
                        .build(&opencode_ui::palette::kit(p))
                        .key("redcode-agent-devices"),
                )
                .child(
                    control(if d.expanded { "Less" } else { "More" })
                        .on_press(|s: &mut App, tx: &mut Tx| {
                            if let Some(d) = edit(s) {
                                d.expanded = !d.expanded;
                            }
                            tx.instant();
                        })
                        .build(&opencode_ui::palette::kit(p))
                        .key("redcode-agent-expand"),
                );
        }
        top = top.child(
            control(if matches!(d.mode, Mode::Agents | Mode::Turns) {
                "Refresh"
            } else {
                "Search"
            })
            .on_press(load)
            .build(&opencode_ui::palette::kit(p))
            .key("redcode-reload"),
        );
    }
    top = top.child(
        control("Close")
            .on_press(close)
            .build(&opencode_ui::palette::kit(p))
            .key("redcode-close"),
    );
    let mut head = col().w_full().px(10.0).py(8.0).gap(6.0).child(top);
    if d.mode == Mode::Agents && d.expanded && !d.busy && d.question.is_none() {
        head = head.child(
            row()
                .w_full()
                .gap(6.)
                .child(
                    control("Browser tab")
                        .on_press(workspace::open)
                        .build(&opencode_ui::palette::kit(p)),
                )
                .child(
                    control("Live activity")
                        .on_press(devices::all_runs)
                        .build(&opencode_ui::palette::kit(p)),
                )
                .child(
                    control("Queue")
                        .on_press(|s: &mut App, tx: &mut Tx| open(s, Mode::Queue, tx))
                        .build(&opencode_ui::palette::kit(p)),
                ),
        );
    }
    let tool_hint = operations::placeholder(d);
    if (d.mode.tool() && tool_hint.is_some())
        || (!d.mode.tool()
            && !d.devices
            && d.timeline.is_none()
            && (d.run.is_none() || d.question.is_some()))
    {
        let hint = if d.mode.tool() {
            tool_hint.unwrap()
        } else if d.question.is_some() {
            "Your answer"
        } else if d.mode == Mode::Turns {
            "Search composer settings and models"
        } else if d.mode == Mode::Agents {
            "Filter by agent, project, model or state"
        } else {
            "Search saved files and press Enter"
        };
        let input = dlg::compact_search_field(&d.input, p, SEARCH, hint)
            .label_static(hint)
            .on_edit_opt(|s: &mut App| edit(s).map(|d| &mut d.input))
            .on_input_change(|s: &mut App, tx: &mut Tx| {
                if let Some(d) = edit(s) {
                    d.selected = 0;
                    if d.mode.tool() {
                        operations::changed(d);
                    } else if !matches!(d.mode, Mode::Agents | Mode::Turns) {
                        d.request = Arc::new(());
                        d.replace(Vec::new(), "Press Enter to search.");
                        d.dirty = true;
                    }
                    tx.instant();
                }
            })
            .on_input_key(key);
        head = head.child(
            dlg::compact_search_row(
                "redcode-field",
                dlg::COMPACT_SEARCH_ROW,
                dlg::compact_search_icon(p),
                input,
                None,
            )
            .w_full(),
        );
    }
    if d.mode.tool() {
        head = head.child(operations::controls(s, p, d));
    }
    if let Some(selected) = d.timeline {
        let kit = &opencode_ui::palette::kit(p);
        let mut filters = row()
            .w_full()
            .center_y()
            .gap(4.)
            .child(
                control(if d.run.is_some() {
                    "Back to run"
                } else {
                    "All runs"
                })
                .on_press(|s: &mut App, tx: &mut Tx| {
                    if let Some(d) = edit(s) {
                        d.timeline = None;
                        d.due = None;
                        d.input = TextEdit::new("");
                        load(s, tx);
                    }
                })
                .build(kit)
                .key("activity-back"),
            )
            .child(col().grow(1.));
        for (i, (filter, name)) in computer_use::Filter::ITEMS.into_iter().enumerate() {
            filters = filters.child(
                widgets::button(
                    name,
                    if filter == selected {
                        rune_kit::ButtonVariant::Neutral
                    } else {
                        rune_kit::ButtonVariant::Ghost
                    },
                )
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    devices::activate(s, devices::Action::Timeline(filter), tx)
                })
                .build(kit)
                .key(format!("activity-filter-{i}")),
            );
        }
        head = head.child(filters);
    }
    let mut results = dlg::compact_results_col("redcode-items");
    if let Some(notice) = d.notice {
        results = results.child(devices::notice(d, p, notice));
    } else {
        head = head.child(
            text(clean(&d.note))
                .font(widgets::BODY)
                .color(p.muted)
                .w_full()
                .wrap(),
        );
    }
    let indices = d.visible();
    let start = d.selected / PAGE * PAGE;
    let count = if d.notice.is_some() { 0 } else { PAGE };
    for (n, &i) in indices.iter().enumerate().skip(start).take(count) {
        let entry = &d.items[i];
        let enabled = !matches!(entry.action, Action::Info) || d.question.is_some();
        let mut option = col()
            .key(format!("redcode-choice-{i}"))
            .w_full()
            .gap(3.0)
            .px(8.0)
            .py(7.0)
            .radius(6.0);
        if let Some(status) = entry.status {
            option = devices::event_row(option, entry, status, p);
        } else {
            option = option.child(
                text(match operations::selected(s, entry) {
                    Some(true) => format!("✓  {}", clean(&entry.name)),
                    Some(false) => format!("○  {}", clean(&entry.name)),
                    None => clean(&entry.name),
                })
                .font(widgets::LABEL)
                .color(p.text)
                .w_full()
                .wrap(),
            );
            if !entry.hint.is_empty() {
                option = option.child(
                    text(clean(&entry.hint))
                        .font(widgets::BODY)
                        .color(p.muted)
                        .w_full()
                        .wrap(),
                );
            }
        }
        if enabled {
            option = option
                .role("option")
                .label(match entry.status {
                    Some(status) => {
                        format!("{}, {}, {}", clean(&entry.name), status, clean(&entry.hint))
                    }
                    None => clean(&entry.name),
                })
                .on_press(move |s: &mut App, tx: &mut Tx| activate(s, i, tx));
        }
        if n == d.selected {
            option = option.fill(p.hover);
        }
        results = results.child(option);
    }
    if !d.busy
        && !d.dirty
        && d.notice.is_none()
        && (d.timeline.is_none() || !d.revision.is_empty())
        && indices.is_empty()
        && d.question.is_none()
        && (matches!(d.mode, Mode::Agents | Mode::Turns) || d.note.starts_with("Select a result"))
    {
        results = results.child(dlg::compact_empty_box(
            p,
            "redcode-empty",
            Some(if d.timeline.is_some() {
                "No matching tool calls."
            } else {
                "No matches"
            }),
        ));
    }
    let scroll = scroller("redcode-scroll")
        .bar(Bar::MenuScroll)
        .build::<App>(p, col().w_full().shrink().min_h(0.0), results);
    let mut card = dlg::compact_list_surface(p, "redcode-dialog", title)
        .w(size.width(win[0]))
        .max_h(size.height(win[1]))
        .child(head)
        .child(rune::hairline(p.border))
        .child(scroll);
    if indices.len() > PAGE {
        let mut footer = row().w_full().center_y().gap(8.0).px(10.0).py(6.0).child(
            text(format!(
                "{}–{} of {}",
                start + 1,
                (start + PAGE).min(indices.len()),
                indices.len()
            ))
            .font(widgets::BODY)
            .color(p.muted)
            .grow(1.0),
        );
        for (label, target) in [
            ("Previous", start.checked_sub(PAGE)),
            (
                "Next",
                (start + PAGE < indices.len()).then_some(start + PAGE),
            ),
        ] {
            if let Some(target) = target {
                footer = footer.child(
                    control(label)
                        .on_press(move |s: &mut App, tx: &mut Tx| {
                            if let Some(d) = edit(s) {
                                d.selected = target;
                                tx.instant();
                            }
                        })
                        .build(&opencode_ui::palette::kit(p)),
                );
            }
        }
        card = card.child(footer);
    }
    widgets::modal(
        "redcode-tools",
        p,
        card.modal_tx(true, close),
        Some(size.top(win[1])),
    )
}
