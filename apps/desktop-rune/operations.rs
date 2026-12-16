//! Native queue and rename workflows. State survives closing the palette in this window.
use super::agent_batch::{Batch, PARALLEL_SENDS, eligible};
use super::rename::{self, Draft, Source};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) static STORES: Slot<Vec<Store>> = Slot::new();

pub(super) struct Store {
    server: Server,
    batch: Batch,
    instruction: String,
    drafts: BTreeMap<(String, String), Draft>,
    saving: BTreeSet<(String, String)>,
}

#[derive(Default)]
pub(super) struct Panel {
    store: usize,
    dir: String,
    choices: BTreeMap<String, String>,
    source: Option<Source>,
    edits: Vec<Draft>,
    stage: Stage,
}
#[derive(Default)]
enum Stage {
    #[default]
    Pick,
    Compose,
    Symbol,
    Name(u32, usize),
    Preview,
    Drafts,
    Review(String),
    Discard(String),
}
#[derive(Clone)]
pub(super) enum Pick {
    Run(String),
    Symbol(u32, usize, String),
    Draft(String),
}

fn store(s: &App) -> &Store {
    &s.kernel.slots.get(&STORES)[dialog(s).unwrap().panel.store]
}

fn state(s: &mut App) -> &mut Store {
    let index = dialog(s).unwrap().panel.store;
    &mut s.kernel.slots.get_mut(&STORES)[index]
}

fn input(d: &mut Dialog, text: &str, tx: &mut Tx) {
    d.input = TextEdit::new(text);
    d.input.focused = true;
    tx.focus(SEARCH, true);
}

pub(super) fn start(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    let dir = d
        .session
        .as_deref()
        .and_then(|id| s.session(id))
        .map(|v| v.directory.clone())
        .unwrap_or_default();
    let server = d.server.clone();
    let mode = d.mode;
    let stores = s.kernel.slots.get_mut(&STORES);
    let index = stores
        .iter()
        .position(|v| same_server(&v.server, &server))
        .unwrap_or_else(|| {
            stores.push(Store {
                server,
                batch: Batch::default(),
                instruction: String::new(),
                drafts: BTreeMap::new(),
                saving: BTreeSet::new(),
            });
            stores.len() - 1
        });
    let d = edit(s).unwrap();
    d.panel.store = index;
    d.panel.dir = dir;
    match mode {
        Mode::Queue => load_runs(s, tx),
        Mode::Drafts => drafts(s, ""),
        Mode::Rename => read_source(s, tx),
        _ => {}
    }
}

pub(super) fn placeholder(d: &Dialog) -> Option<&'static str> {
    if d.busy {
        return None;
    }
    match d.panel.stage {
        Stage::Pick => Some("Filter by agent, state or project"),
        Stage::Compose => Some("Shared instruction"),
        Stage::Symbol => Some("Search for a symbol in the open file"),
        Stage::Name(..) => Some("New symbol name"),
        _ => None,
    }
}
pub(super) fn filters(d: &Dialog) -> bool {
    matches!(d.panel.stage, Stage::Pick)
}
pub(super) fn changed(d: &mut Dialog) {
    if matches!(d.panel.stage, Stage::Symbol) {
        symbols(d);
    }
}
pub(super) fn enter(s: &mut App, tx: &mut Tx) -> bool {
    let Some(d) = dialog(s) else { return false };
    if d.busy {
        return true;
    }
    match d.panel.stage {
        Stage::Name(..) => request_preview(s, tx),
        Stage::Compose => send(s, tx),
        _ => return false,
    }
    true
}

fn waiting(s: &mut App, note: &str) -> Arc<()> {
    let d = edit(s).unwrap();
    d.request = Arc::new(());
    d.replace(vec![], note);
    d.busy = true;
    d.input.focused = false;
    d.request.clone()
}
fn current(s: &App, token: &Arc<()>) -> bool {
    dialog(s).is_some_and(|d| Arc::ptr_eq(token, &d.request) && d.current(s))
}

fn load_runs(s: &mut App, tx: &mut Tx) {
    if state(s).batch.sending {
        waiting(s, "Queuing instructions…");
        return;
    }
    let d = edit(s).unwrap();
    d.panel.stage = Stage::Pick;
    d.panel.choices.clear();
    let token = waiting(s, "Loading runs…");
    tx.instant();
    s.job(move |server| {
        let result = server.get_within("/api/harness", Duration::from_secs(15));
        Box::new(move |s, tx| {
            if !current(s, &token) {
                return;
            }
            let report = store(s).batch.report.clone();
            let d = edit(s).unwrap();
            tx.instant();
            let Ok(data) = result else {
                d.replace(vec![], "Runs unavailable. Refresh before queuing.");
                return;
            };
            let mut items = Vec::new();
            for run in list(&data, "runs") {
                let id = value(run, "id");
                let status = value(run, "state");
                if !valid_id(id) || !eligible(status) || d.panel.choices.contains_key(id) {
                    continue;
                }
                let label = format!(
                    "{} · {status} · {}",
                    value(run, "driver"),
                    value(run, "directory")
                );
                d.panel.choices.insert(id.into(), label.clone());
                items.push(item(
                    label,
                    format!("{}  {id}", value(run, "model")),
                    Action::Tool(Pick::Run(id.into())),
                ));
            }
            let note = if !report.is_empty() {
                report
            } else if items.is_empty() {
                "No runs can accept instructions.".into()
            } else {
                "Select runs to queue one instruction. Active work will continue.".into()
            };
            d.replace(items, note);
            d.input.focused = true;
            tx.focus(SEARCH, true);
        })
    });
}

fn select_page(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if d.busy || !d.current(s) {
        return;
    }
    let ids: Vec<_> = d
        .visible()
        .into_iter()
        .skip(d.selected / PAGE * PAGE)
        .take(PAGE)
        .filter_map(|i| match &d.items[i].action {
            Action::Tool(Pick::Run(id)) => Some(id.clone()),
            _ => None,
        })
        .collect();
    state(s).batch.targets.extend(ids);
    tx.instant();
}

fn compose(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    let data = store(s);
    if d.busy || !d.current(s) || data.batch.targets.is_empty() || data.batch.sending {
        return;
    }
    let items = data
        .batch
        .targets
        .iter()
        .map(|id| {
            item(
                d.panel
                    .choices
                    .get(id)
                    .map_or("Unavailable", String::as_str),
                id,
                Action::Tool(Pick::Run(id.clone())),
            )
        })
        .collect();
    let text = data.instruction.clone();
    let d = edit(s).unwrap();
    d.panel.stage = Stage::Compose;
    d.replace(items, "Review the recipients. Select a run to remove it.");
    input(d, &text, tx);
    tx.instant();
}
fn back(s: &mut App, tx: &mut Tx) {
    let text = dialog(s).unwrap().input.text.to_string();
    state(s).instruction = text;
    input(edit(s).unwrap(), "", tx);
    load_runs(s, tx);
}

fn deliver(server: &Server, jobs: Vec<(String, String)>, text: &str) -> BTreeMap<String, String> {
    // Check eligibility again immediately before sending. Never turn a queue into a steer.
    let snapshot = server
        .get_within("/api/harness", Duration::from_secs(15))
        .unwrap_or(Value::Null);
    let allowed: BTreeSet<_> = list(&snapshot, "runs")
        .iter()
        .filter(|r| eligible(value(r, "state")))
        .map(|r| value(r, "id"))
        .collect();
    let mut failures = BTreeMap::new();
    for group in jobs.chunks(PARALLEL_SENDS) {
        std::thread::scope(|scope| {
            let mut sent = vec![];
            for (run, key) in group {
                if !allowed.contains(run.as_str()) || !valid_id(run) {
                    failures.insert(run.clone(), "Run unavailable".into());
                    continue;
                }
                let api = server.clone();
                let result = std::thread::Builder::new()
                    .name("redcode-queue".into())
                    .spawn_scoped(scope, move || {
                        api.write(
                            "POST",
                            &format!("/api/harness/runs/{run}/prompt"),
                            Some(json!({"id":key,"text":text,"delivery":"queue"})),
                        )
                        .is_ok()
                    });
                sent.push((run, result));
            }
            for (run, result) in sent {
                if !result.is_ok_and(|job| job.join().unwrap_or(false)) {
                    failures.insert(run.clone(), "Delivery not confirmed".into());
                }
            }
        });
    }
    failures
}

fn send(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if d.busy || !d.current(s) || !s.can_write() || !matches!(d.panel.stage, Stage::Compose) {
        return;
    }
    let text = d.input.text.trim().to_owned();
    let index = d.panel.store;
    let data = state(s);
    let jobs = data.batch.prepare(&text);
    if jobs.is_empty() {
        return;
    }
    data.instruction = text.clone();
    waiting(s, "Queuing instructions…");
    tx.instant();
    s.job(move |server| {
        let failures = deliver(server, jobs, &text);
        Box::new(move |s, tx| {
            let data = &mut s.kernel.slots.get_mut(&STORES)[index];
            data.batch.finish(failures);
            if data.batch.targets.is_empty() {
                data.instruction.clear()
            }
            if dialog(s)
                .is_some_and(|d| d.mode == Mode::Queue && d.panel.store == index && d.current(s))
            {
                input(edit(s).unwrap(), "", tx);
                load_runs(s, tx);
            }
        })
    })
}

fn query(dir: &str) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair("location[directory]", dir)
        .finish()
}
fn read(server: &Server, dir: &str, path: &str) -> Option<String> {
    if dir.is_empty() || !rename::valid_path(path) {
        return None;
    }
    let mut url = url::Url::parse("http://localhost/api/fs/read/").ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(path.split('/'));
    let route = format!("{}?{}", url.path(), query(dir));
    let bytes = server
        .get_bytes_with_limit(&route, rename::MAX_FILE as u64)
        .ok()?;
    String::from_utf8(bytes).ok()
}

fn read_source(s: &mut App, tx: &mut Tx) {
    let Some((sid, Some(path))) = s.active_file_tab() else {
        return close(s, tx);
    };
    let d = dialog(s).unwrap();
    if Some(&sid) != d.session.as_ref() {
        return close(s, tx);
    }
    let lines = s
        .kernel
        .slots
        .get(&crate::files::FILES)
        .sessions
        .get(&sid)
        .and_then(|ws| ws.docs.get(&path))
        .and_then(|doc| doc.selection())
        .map(|v| v.ordered());
    let dir = d.panel.dir.clone();
    let token = waiting(s, "Reading source…");
    s.job(move |server| {
        let source = read(server, &dir, &path).and_then(|raw| {
            Some(Source {
                path,
                text: rename::normalized(&raw)?,
                raw,
                lines,
            })
        });
        Box::new(move |s, tx| {
            if !current(s, &token) {
                return;
            }
            let d = edit(s).unwrap();
            d.panel.stage = Stage::Symbol;
            d.busy = false;
            d.panel.source = source;
            input(d, "", tx);
            symbols(d);
            tx.instant();
        })
    });
}

fn symbols(d: &mut Dialog) {
    let Some(source) = &d.panel.source else {
        d.replace(vec![], "Open a UTF-8 source file of at most 512 KiB.");
        return;
    };
    let q = d.input.text.trim();
    let matches = source.occurrences(q);
    let note = if matches.len() > 100 {
        "Showing 100 occurrences. Refine the search."
    } else if matches.is_empty() {
        "Type a symbol name to search the current file."
    } else {
        "Choose the occurrence that identifies the symbol."
    };
    let items = matches
        .into_iter()
        .take(100)
        .map(|(line, col, name)| {
            let label = format!("{}:{}:{}", source.path, line, col + 1);
            item(
                &name,
                label,
                Action::Tool(Pick::Symbol(line, col, name.clone())),
            )
        })
        .collect();
    d.replace(items, note);
}

fn request_preview(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if !d.current(s) || d.busy {
        return;
    }
    let Stage::Name(line, character) = d.panel.stage else {
        return;
    };
    let Some(src) = &d.panel.source else { return };
    let name = d.input.text.trim();
    if name.is_empty() {
        return;
    }
    let body = json!({"operation":"rename","path":src.path,"text":src.text,"line":line,"character":character,"name":name});
    let route = format!(
        "/api/experimental/fs/editor-navigate?{}",
        query(&d.panel.dir)
    );
    let token = waiting(s, "Preparing rename preview…");
    tx.instant();
    s.job(move |server| {
        let result = server.write("POST", &route, Some(body));
        Box::new(move |s, tx| {
            if !current(s, &token) {
                return;
            }
            let d = edit(s).unwrap();
            let source = d.panel.source.as_ref().unwrap();
            let preview = result
                .map_err(|_| "Could not load a rename preview.")
                .and_then(|v| rename::preview(&v["data"], source));
            match preview {
                Err(note) => {
                    d.replace(vec![], note);
                    d.input.focused = true;
                    tx.focus(SEARCH, true);
                }
                Ok(edits) => {
                    let rows = diff(&edits);
                    let changes: usize = edits.iter().map(|e| e.count).sum();
                    d.replace(
                        rows,
                        format!(
                            "{changes} {} in {} {}. Nothing has been saved.",
                            if changes == 1 { "change" } else { "changes" },
                            edits.len(),
                            if edits.len() == 1 { "file" } else { "files" }
                        ),
                    );
                    d.panel.edits = edits;
                    d.panel.stage = Stage::Preview;
                }
            }
            tx.instant();
        })
    });
}

fn diff(edits: &[Draft]) -> Vec<Item> {
    let mut rows = Vec::new();
    for edit in edits {
        for (line, old, new) in edit.changes() {
            rows.push(item(
                format!("{}:{line}   − {old}", edit.path),
                format!("+ {new}"),
                Action::Info,
            ));
        }
    }
    rows
}

fn drafts(s: &mut App, note: &str) {
    let dir = &dialog(s).unwrap().panel.dir;
    let data = store(s);
    let items: Vec<_> = data
        .drafts
        .iter()
        .filter(|((folder, _), _)| folder == dir)
        .map(|(key, e)| {
            item(
                &e.path,
                if data.saving.contains(key) {
                    "Saving…".into()
                } else {
                    format!(
                        "{} {}",
                        e.count,
                        if e.count == 1 { "change" } else { "changes" }
                    )
                },
                Action::Tool(Pick::Draft(e.path.clone())),
            )
        })
        .collect();
    let count = items.len();
    let d = edit(s).unwrap();
    d.panel.source = None;
    d.panel.stage = Stage::Drafts;
    d.replace(
        items,
        format!(
            "{note}  {count} unsaved {} in this window. Review and save each draft separately.",
            if count == 1 { "file" } else { "files" }
        ),
    );
}
fn stage(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if d.busy || !d.current(s) || !matches!(d.panel.stage, Stage::Preview) {
        return;
    }
    let dir = d.panel.dir.clone();
    if d.panel.edits.iter().any(|e| {
        store(s)
            .drafts
            .keys()
            .any(|(folder, p)| folder == &dir && p.eq_ignore_ascii_case(&e.path))
    }) {
        edit(s).unwrap().note =
            "An affected file has a draft. Resolve it in Rename drafts first.".into();
        tx.instant();
        return;
    }
    let edits = std::mem::take(&mut edit(s).unwrap().panel.edits);
    for draft in edits {
        state(s)
            .drafts
            .insert((dir.clone(), draft.path.clone()), draft);
    }
    drafts(s, "Applied to drafts.");
    tx.instant();
}

fn save(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    let Stage::Review(path) = &d.panel.stage else {
        return;
    };
    if !d.current(s) || d.busy || !s.can_write() {
        return;
    }
    let key = (d.panel.dir.clone(), path.clone());
    let index = d.panel.store;
    let Some(draft) = store(s).drafts.get(&key) else {
        return;
    };
    let body = json!({"path":draft.path,"original":draft.original,"text":draft.text});
    if !state(s).saving.insert(key.clone()) {
        return;
    }
    let token = waiting(s, "Saving draft…");
    tx.instant();
    s.job(move |server| {
        let path = format!("/api/experimental/fs/review-save?{}", query(&key.0));
        let result = server.write("POST", &path, Some(body));
        Box::new(move |s, tx| {
            let data = &mut s.kernel.slots.get_mut(&STORES)[index];
            data.saving.remove(&key);
            let status = result
                .as_ref()
                .ok()
                .and_then(|v| v["data"]["status"].as_str());
            let note = match status {
                Some("saved") => {
                    data.drafts.remove(&key);
                    "Saved."
                }
                Some("conflict") => "File changed on disk. Your draft was kept.",
                _ => "Save not confirmed. Your draft was kept.",
            };
            if current(s, &token) {
                if status == Some("saved")
                    && let Some(sid) = s.active_session_id().map(str::to_owned)
                {
                    opencode_feature_files::watch::reload(s, &sid, &key.1);
                }
                drafts(s, note);
            } else if dialog(s).is_some_and(|d| {
                d.panel.store == index
                    && d.panel.dir == key.0
                    && matches!(d.panel.stage, Stage::Drafts)
            }) {
                drafts(s, note);
            }
            tx.instant();
        })
    });
}

fn discard(s: &mut App, tx: &mut Tx) {
    let Some(d) = dialog(s) else { return };
    if !d.current(s) || d.busy {
        return;
    }
    match &d.panel.stage {
        Stage::Review(path) => {
            let path = path.clone();
            let d = edit(s).unwrap();
            d.note = format!("Discard the unsaved rename in {path}?");
            d.panel.stage = Stage::Discard(path);
        }
        Stage::Discard(path) => {
            let key = (d.panel.dir.clone(), path.clone());
            if !store(s).saving.contains(&key) {
                state(s).drafts.remove(&key);
            }
            drafts(s, "Discarded.");
        }
        _ => {}
    }
    tx.instant();
}
pub(super) fn pick(s: &mut App, action: Pick, tx: &mut Tx) {
    match action {
        Pick::Run(id) => {
            let composing = matches!(dialog(s).unwrap().panel.stage, Stage::Compose);
            let data = state(s);
            if data.batch.sending {
                return;
            }
            if !data.batch.targets.remove(&id) {
                data.batch.targets.insert(id);
            }
            data.batch.report.clear();
            if composing {
                let text = dialog(s).unwrap().input.text.to_string();
                state(s).instruction = text;
                if store(s).batch.targets.is_empty() {
                    back(s, tx)
                } else {
                    compose(s, tx)
                }
            }
        }
        Pick::Symbol(line, col, name) => {
            let d = edit(s).unwrap();
            d.panel.stage = Stage::Name(line, col);
            d.replace(
                vec![],
                format!("Rename {name} at line {line}, column {}.", col + 1),
            );
            input(d, "", tx);
        }
        Pick::Draft(path) => {
            let key = (dialog(s).unwrap().panel.dir.clone(), path.clone());
            let data = store(s);
            if data.saving.contains(&key) {
                return;
            }
            let Some(draft) = data.drafts.get(&key) else {
                return;
            };
            let rows = diff(std::slice::from_ref(draft));
            let d = edit(s).unwrap();
            d.panel.stage = Stage::Review(path.clone());
            d.replace(rows, format!("Unsaved draft · {path}"));
        }
    }
    tx.instant();
}

pub(super) fn selected(s: &App, entry: &Item) -> Option<bool> {
    if let Action::Tool(Pick::Run(id)) = &entry.action {
        Some(store(s).batch.targets.contains(id))
    } else {
        None
    }
}

pub(super) fn controls(s: &App, p: &opencode_ui::palette::Pal, d: &Dialog) -> El {
    let mut bar = row().w_full().gap(6.0).center_y();
    if d.busy || !d.current(s) {
        return bar;
    }
    let data = store(s);
    let count = data.batch.targets.len();
    let btn = |label: &str, action: fn(&mut App, &mut Tx), disabled: bool| {
        widgets::button(label.to_string(), rune_kit::ButtonVariant::Neutral)
            .disabled(disabled)
            .on_press(action)
            .build(&opencode_ui::palette::kit(p))
            .key(format!("redcode-{label}"))
    };
    match &d.panel.stage {
        Stage::Pick => {
            bar = bar
                .child(btn("Select visible", select_page, d.items.is_empty()))
                .child(btn(
                    "Clear",
                    |s, tx| {
                        let data = state(s);
                        data.batch = Batch::default();
                        data.instruction.clear();
                        tx.instant();
                    },
                    count == 0,
                ))
                .child(btn("Refresh", load_runs, false));
            bar = bar.child(btn(&format!("Review ({count})"), compose, count == 0));
        }
        Stage::Compose => {
            bar = bar.child(btn("Back", back, false)).child(btn(
                &format!("Queue for {count}"),
                send,
                !s.can_write() || d.input.text.trim().is_empty() || count == 0,
            ));
        }
        Stage::Name(..) => {
            bar = bar.child(btn(
                "Preview rename",
                request_preview,
                d.input.text.trim().is_empty(),
            ))
        }
        Stage::Preview => bar = bar.child(btn("Apply to drafts", stage, d.panel.edits.is_empty())),
        Stage::Review(_) => {
            bar = bar
                .child(btn(
                    "All drafts",
                    |s, tx| {
                        drafts(s, "");
                        tx.instant();
                    },
                    false,
                ))
                .child(btn("Save draft", save, !s.can_write()))
                .child(btn("Discard", discard, false))
        }
        Stage::Discard(_) => {
            bar = bar
                .child(btn(
                    "Cancel",
                    |s, tx| {
                        drafts(s, "");
                        tx.instant();
                    },
                    false,
                ))
                .child(btn("Confirm discard", discard, false))
        }
        _ => {}
    }
    bar
}
