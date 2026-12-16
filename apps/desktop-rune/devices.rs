//! Rune adapter. The command center owns the async job and confirmation lifetime.
use super::computer_use::{Binding, Device, Filter, Operation, TOOLS};
use super::{Action as Choice, *};
use opencode_ui::palette::Pal;
use rune_kit::{Badge, BadgeVariant, ButtonVariant, Callout};
#[allow(dead_code)]
#[path = "../view/home/home_tokens.rs"]
mod tokens;

#[derive(Clone, Copy)]
pub(super) enum Notice {
    Approval(&'static str),
    Offline,
    Error,
}

pub(super) fn notice(d: &Dialog, p: &Pal, notice: Notice) -> El {
    let kit = &opencode_ui::palette::kit(p);
    let panel = match notice {
        Notice::Approval(title) => {
            let mut panel = Callout::warning()
                .title(title)
                .role("alertdialog")
                .label(title);
            for (i, entry) in d.items.iter().enumerate() {
                let variant = match (i == d.selected, i) {
                    (false, _) => ButtonVariant::Ghost,
                    (true, 0) => ButtonVariant::Neutral,
                    _ => ButtonVariant::Warning,
                };
                panel = panel.action(
                    widgets::button(entry.name.clone(), variant)
                        .on_press(move |s: &mut App, tx: &mut Tx| super::activate(s, i, tx))
                        .build(kit)
                        .key(format!("redcode-choice-{i}")),
                );
            }
            panel
        }
        Notice::Offline => Callout::warning()
            .title("Activity offline")
            .role("alert")
            .action(
                widgets::button("Retry now", ButtonVariant::Outline)
                    .on_press(load)
                    .build(kit)
                    .key("activity-retry"),
            ),
        Notice::Error => Callout::danger().title("Computer Use").role("alert"),
    };
    panel.description(clean(&d.note)).build(kit)
}

pub(super) fn event_row(option: El, entry: &Item, status: &'static str, p: &Pal) -> El {
    let variant = match status {
        "Completed" => BadgeVariant::Success,
        "Running" => BadgeVariant::Accent,
        "Failed" => BadgeVariant::Danger,
        _ => BadgeVariant::Warning,
    };
    let badge = Badge::new(status)
        .variant(variant)
        .build(&opencode_ui::palette::kit(p));
    option
        .child(
            row()
                .w_full()
                .center_y()
                .gap(tokens::GAP)
                .child(
                    text(clean(&entry.name))
                        .font(rune::TextStyle::new(tokens::BODY, 620.).lh(20.))
                        .color(p.text)
                        .grow(1.)
                        .min_w(0.)
                        .wrap(),
                )
                .child(badge),
        )
        .child(
            text(clean(&entry.hint))
                .font(rune::TextStyle::new(tokens::CAPTION, 440.).lh(16.))
                .color(p.muted)
                .w_full()
                .wrap(),
        )
}

#[derive(Clone)]
pub(super) enum Action {
    Host,
    Apply(Arc<Device>, Operation, bool),
    Revoke(Binding, bool),
    Timeline(Filter),
}

pub(super) fn toggle(s: &mut App, tx: &mut Tx) {
    let Some(d) = edit(s) else { return };
    if d.busy {
        return;
    }
    d.devices = !d.devices;
    d.run = None;
    d.timeline = None;
    d.input = TextEdit::new("");
    d.question = None;
    load(s, tx);
}

pub(super) fn all_runs(s: &mut App, tx: &mut Tx) {
    if let Some(d) = edit(s) {
        d.run = None;
        d.timeline = Some(Filter::All);
        d.devices = false;
        d.expanded = false;
        d.input = TextEdit::new("");
        load(s, tx);
    }
}

fn workspace(s: &App) -> String {
    dialog(s)
        .and_then(|d| d.session.as_deref())
        .and_then(|id| s.session(id))
        .map(|v| v.directory.clone())
        .or_else(|| s.home_selected().map(|v| v.directory.clone()))
        .unwrap_or_default()
}

fn show_host(d: &mut Dialog, host: Device, dir: &str) {
    let host = Arc::new(host);
    let mut items = vec![item("Computer Use", host.summary(), Choice::Info)];
    for op in host.operations(dir) {
        items.push(item(
            op.title(),
            match op {
                Operation::Launch(_, _) => clean(dir),
                Operation::Install => host.package.clone(),
                _ => host.host.clone(),
            },
            Choice::Device(Action::Apply(host.clone(), op, false)),
        ));
    }
    if host.ready() && dir.is_empty() {
        items.push(item(
            "Select a project or open a session to launch a run.",
            "",
            Choice::Info,
        ));
    }
    if !host.diagnosis.is_empty() {
        items.push(item("Latest diagnosis", &host.diagnosis, Choice::Info))
    }
    d.replace(items,"Computer Use · Host settings apply to this service. Grant access separately for each new run.");
}

fn show_timeline(d: &mut Dialog, data: &Value, filter: Filter) {
    let mut items = Vec::new();
    let events = computer_use::timeline(data, filter);
    let total = events.len();
    let running = events.iter().filter(|e| e.status == "Running").count();
    for e in events {
        let meta = e.metadata(d.run.is_none());
        let mut entry = item(
            e.title,
            meta,
            if d.run.is_none() {
                Choice::Inspect(e.run)
            } else {
                Choice::Info
            },
        );
        entry.status = Some(e.status);
        items.push(entry);
    }
    let index = d.selected.min(items.len().saturating_sub(1));
    d.replace(
        items,
        format!("Live · Tool activity · {total} shown · {running} running"),
    );
    d.selected = index;
}

pub(super) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    let Some(d) = dialog(s) else { return false };
    let (Some(filter), Some(due)) = (d.timeline, d.due) else {
        return false;
    };
    if d.busy || d.hidden || !d.current(s) {
        return false;
    }
    let now = rune::time::Instant::now();
    if due > now {
        tx.wake_after(due.saturating_duration_since(now));
        return false;
    }
    let run = d.run.clone();
    let Some(path) = computer_use::watch_path(run.as_deref(), &d.revision) else {
        return false;
    };
    let token = d.request.clone();
    edit(s).unwrap().due = None;
    s.job(move |server| {
        let data = server.get_within(&path, Duration::from_secs(10));
        Box::new(move |s, tx| {
            if !current(s, &token) {
                return;
            }
            let d = edit(s).unwrap();
            if d.timeline != Some(filter) || d.run != run {
                return;
            }
            let delay = if let Ok(data) = data
                && let Some(cursor) = computer_use::revision(&data, run.as_deref())
            {
                if cursor != d.revision {
                    d.revision = cursor.to_owned();
                    show_timeline(d, &data, filter);
                    tx.instant();
                }
                Duration::from_millis(120)
            } else {
                d.revision.clear();
                d.replace(vec![], computer_use::OFFLINE_HINT);
                d.notice = Some(Notice::Offline);
                tx.instant();
                Duration::from_secs(4)
            };
            d.due = Some(rune::time::Instant::now() + delay);
            if !d.hidden {
                tx.wake_after(delay)
            }
        })
    });
    false
}

pub(super) fn activate(s: &mut App, op: Action, tx: &mut Tx) {
    let dir = workspace(s);
    let Some(d) = edit(s) else { return };
    match op {
        Action::Host => load_host(s, tx, None),
        Action::Timeline(filter) => {
            d.timeline = Some(filter);
            load(s, tx)
        }
        Action::Apply(host, op, false) if op != Operation::Diagnose => {
            let msg = host.confirm(&op);
            let title = op.approval_title();
            d.replace(
                vec![
                    item(
                        "Cancel",
                        "Keep existing settings",
                        Choice::Device(Action::Host),
                    ),
                    item("Approve", "", Choice::Device(Action::Apply(host, op, true))),
                ],
                msg,
            );
            d.notice = Some(Notice::Approval(title));
        }
        Action::Apply(host, op, _) => {
            if matches!(&op,Operation::Launch(_,path) if path!=&dir) {
                d.replace(vec![], "Project changed. Refresh to review.");
                d.notice = Some(Notice::Error);
                return;
            }
            load_host(s, tx, Some((host, op)));
        }
        Action::Revoke(binding, false) => {
            let msg = binding.confirm();
            d.replace(
                vec![
                    item(
                        "Cancel",
                        "Return to the run",
                        Choice::Inspect(binding.run.clone()),
                    ),
                    item("Revoke", "", Choice::Device(Action::Revoke(binding, true))),
                ],
                msg,
            );
            d.notice = Some(Notice::Approval(computer_use::REVOKE_TITLE));
        }
        Action::Revoke(binding, true) => {
            if d.run.as_ref() != Some(&binding.run) || !s.can_write() {
                return;
            }
            let token = begin(s, tx);
            s.job(move |server| {
                let revoked = server
                    .write("DELETE", &binding.path(), None)
                    .is_ok_and(|r| binding.revoked(&r));
                Box::new(move |s, tx| {
                    if !current(s, &token) {
                        return;
                    }
                    if revoked {
                        load(s, tx);
                    } else if let Some(d) = edit(s) {
                        d.replace(
                            vec![],
                            "Revocation unconfirmed. Refresh the run before retrying.",
                        );
                        d.notice = Some(Notice::Error);
                    }
                    tx.instant();
                })
            });
        }
    }
}
fn current(s: &App, token: &Arc<()>) -> bool {
    dialog(s).is_some_and(|d| d.current(s) && Arc::ptr_eq(&d.request, token))
}
fn begin(s: &mut App, tx: &mut Tx) -> Arc<()> {
    let token = Arc::new(());
    let d = edit(s).unwrap();
    d.request = token.clone();
    d.replace(vec![], "Contacting host…");
    d.busy = true;
    tx.instant();
    token
}
pub(super) fn load_host(s: &mut App, tx: &mut Tx, change: Option<(Arc<Device>, Operation)>) {
    if !dialog(s).is_some_and(|d| !d.busy && d.devices && d.current(s)) {
        return;
    }
    if change.is_some() && !s.can_write() {
        let d = edit(s).unwrap();
        d.replace(vec![], "Read-only connection.");
        d.notice = Some(Notice::Error);
        tx.instant();
        return;
    }
    let token = begin(s, tx);
    s.job(move |server| {
        let request = || -> Result<(Option<Device>, Option<String>), &'static str> {
            let read = || {
                server
                    .get_within(TOOLS, Duration::from_secs(12))
                    .map_err(|_| "Device discovery unavailable. Check server access.")
            };
            let mut data = read()?;
            if let Some((host, op)) = &change {
                let (path, body) = host.prepare(&data, op)?;
                let reply = server.write("POST", path, body).map_err(
                    |_| "Action unconfirmed. Refresh the host and runs before retrying.",
                )?;
                if matches!(op, Operation::Launch(_, _)) {
                    let binding = Binding::read(&reply)
                        .filter(|b| b.host == host.host)
                        .ok_or("Run binding unconfirmed. Check all runs.")?;
                    return Ok((None, Some(binding.run)));
                }
                data = read()?;
            }
            Ok((
                Some(Device::read(&data).ok_or("Computer Use is unavailable on this service.")?),
                None,
            ))
        };
        let result = request();
        Box::new(move |s, tx| {
            if !current(s, &token) {
                return;
            }
            let dir = workspace(s);
            let d = edit(s).unwrap();
            d.busy = false;
            match result {
                Ok((Some(host), _)) => show_host(d, host, &dir),
                Ok((_, Some(id))) => {
                    d.run = Some(id);
                    d.devices = false;
                    load(s, tx)
                }
                Err(e) => {
                    d.replace(vec![], e);
                    d.notice = Some(Notice::Error);
                }
                _ => {}
            }
            tx.instant();
        })
    });
}
