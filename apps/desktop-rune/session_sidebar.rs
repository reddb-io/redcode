//! Session controls for the horizontal Redcode shell. State belongs to the window.
use super::super::sidebar::selection;
use super::*;
use opencode_kernel::{KernelBuilder, Slot};
use opencode_kit::servers::ServerKey;
use opencode_ui::dialog as dlg;
use rune::TextEdit;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Menu {
    server: Option<ServerKey>,
    filter: Option<TextEdit>,
    children: Option<TextEdit>,
    selecting: bool,
    ticket: Option<Arc<()>>,
    families: Vec<Member>,
    pending_roots: HashSet<String>,
    failure: bool,
    limit: usize,
    confirm: Option<Vec<String>>,
    archiving: Option<Arc<()>>,
    message: Option<String>,
}
const PAGE: usize = 40;
static MENU: Slot<Menu> = Slot::new();
pub(crate) fn register(b: &mut KernelBuilder<App>) {
    b.register_slot(&MENU);
}
fn current(s: &App) -> Option<&Menu> {
    let menu = s.kernel.slots.get(&MENU);
    (menu.server.as_ref() == Some(crate::servers::runtime::active(s))).then_some(menu)
}
fn change(s: &mut App) -> &mut Menu {
    let server = crate::servers::runtime::active(s).clone();
    let menu = s.kernel.slots.get_mut(&MENU);
    if menu.server.as_ref() != Some(&server) {
        *menu = Menu {
            server: Some(server),
            ..Default::default()
        };
    }
    menu
}

pub(crate) fn selecting(s: &App) -> bool {
    top_tabs() && current(s).is_some_and(|m| m.selecting)
}
pub(crate) fn delegates(s: &App) -> bool {
    top_tabs() && current(s).is_some_and(|m| m.children.is_some())
}
pub(crate) fn query(s: &App) -> String {
    if !top_tabs() {
        return String::new();
    }
    current(s)
        .and_then(|m| m.filter.as_ref())
        .map(|q| q.text.trim().to_lowercase())
        .unwrap_or_default()
}
pub(crate) fn dismiss(s: &mut App, tx: &mut Tx) {
    selection::clear(s, tx);
    let menu = change(s);
    menu.selecting = false;
    menu.children = None;
    menu.ticket = None;
    menu.families.clear();
    menu.pending_roots.clear();
    menu.confirm = None;
    menu.message = None;
    menu.failure = false;
    tx.instant();
}

pub(super) fn field(s: &App, p: &Pal) -> El {
    let children = delegates(s);
    let placeholder = if children {
        "Find subagents"
    } else {
        "Filter sessions"
    };
    let key = "redcode-session-filter";
    let empty = TextEdit::new("");
    let input = current(s)
        .and_then(|m| {
            if children {
                m.children.as_ref()
            } else {
                m.filter.as_ref()
            }
        })
        .unwrap_or(&empty);
    let edit = dlg::compact_search_field(input, p, key, placeholder)
        .label_static(placeholder)
        .on_edit_opt(|s: &mut App| {
            let menu = change(s);
            if menu.children.is_some() {
                menu.children.as_mut()
            } else {
                Some(menu.filter.get_or_insert_with(|| TextEdit::new("")))
            }
        })
        .on_input_change(|s: &mut App, tx: &mut Tx| {
            change(s).confirm = None;
            change(s).message = None;
            selection::clear(s, tx);
            change(s).limit = PAGE;
            tx.scroll_to_instant("recent-scroll", 0., 0.);
            tx.scroll_to_instant("redcode-family-scroll", 0., 0.);
            tx.instant();
        });
    let clear = (!input.text.is_empty()).then(|| {
        action(p, "redcode-clear-filter", "Clear filter", &ic::CLOSE).on_press(
            |s: &mut App, tx: &mut Tx| {
                change(s).confirm = None;
                change(s).message = None;
                selection::clear(s, tx);
                let m = change(s);
                if m.children.is_some() {
                    m.children = Some(TextEdit::new(""))
                } else {
                    m.filter = None
                }
                m.limit = PAGE;
                tx.instant();
            },
        )
    });
    dlg::compact_search_row(key, dlg::COMPACT_SEARCH_ROW, el(), edit, clear)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .radius(RADIUS)
        .fill(tone(p, SELECTED, p.hover))
}

fn tab(p: &Pal, key: &'static str, name: &'static str, active: bool) -> El {
    let b = el()
        .key(key)
        .role("button")
        .label(name)
        .expanded(active)
        .grow(1.)
        .shrink()
        .min_w(0.)
        .h(CONTROL)
        .radius(RADIUS)
        .center()
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .child(
            text(name)
                .font(TextStyle::new(CAPTION, 500.))
                .color(if active { p.text } else { p.muted })
                .truncate(),
        );
    if active {
        b.fill(tone(p, SELECTED, p.pressed))
    } else {
        b
    }
}

pub(super) fn controls(s: &App, p: &Pal) -> El {
    let mut buttons = row().w_full().gap(GAP).pr(GAP);
    if current(s).is_some_and(|m| m.confirm.is_some()) {
        return buttons
            .child(
                tab(p, "redcode-confirm-archive", "Confirm archive", false)
                    .on_press(|s: &mut App, tx: &mut Tx| archive(s, tx)),
            )
            .child(tab(p, "redcode-cancel-archive", "Cancel", false).on_press(
                |s: &mut App, tx: &mut Tx| {
                    change(s).confirm = None;
                    tx.instant();
                },
            ));
    }
    if delegates(s) {
        return buttons
            .child(
                tab(p, "redcode-subagents", "Subagents", true)
                    .on_press(|s: &mut App, tx: &mut Tx| dismiss(s, tx)),
            )
            .child(
                tab(p, "redcode-subagents-refresh", "Refresh", false)
                    .on_press(|s: &mut App, tx: &mut Tx| load(s, tx)),
            );
    }
    let active = selecting(s) || selection::is_active(s);
    buttons = if active {
        buttons.child(
            tab(p, "redcode-select-all", "Select visible", false).on_press(
                |s: &mut App, tx: &mut Tx| {
                    change(s).selecting = true;
                    selection::select_visible(s, tx);
                },
            ),
        )
    } else {
        buttons.child(tab(p, "redcode-subagents", "Subagents", false).on_press(
            |s: &mut App, tx: &mut Tx| {
                change(s).children = Some(TextEdit::new(""));
                load(s, tx);
            },
        ))
    };
    buttons.child(
        tab(
            p,
            "redcode-select",
            if active { "Cancel" } else { "Select" },
            active,
        )
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if active {
                dismiss(s, tx)
            } else {
                change(s).selecting = true;
                tx.instant();
            }
        }),
    )
}

fn archive_ids(s: &App) -> Vec<String> {
    let here = crate::servers::runtime::active(s);
    selection::summary(s)
        .archivable
        .into_iter()
        .filter(|x| {
            &x.server == here
                && s.session(&x.session_id)
                    .is_some_and(|info| info.parent.is_none() && !info.is_archived())
        })
        .map(|x| x.session_id)
        .collect()
}

pub(crate) fn ask_archive(s: &mut App, tx: &mut Tx) {
    if current(s).is_some_and(|m| m.archiving.is_some()) {
        return;
    }
    let ids = archive_ids(s);
    let m = change(s);
    m.message = None;
    m.confirm = (!ids.is_empty()).then_some(ids);
    tx.instant();
}

fn archive(s: &mut App, tx: &mut Tx) {
    let Some(ids) = change(s).confirm.take() else {
        return;
    };
    if !s.can_write() || ids != archive_ids(s) {
        change(s).message =
            Some("Selection or server access changed. Review the selection.".into());
        tx.instant();
        return;
    }
    let Some(origin) = s.live_server_ref().cloned() else {
        return;
    };
    // Client-side queues may not be visible in the daemon's activity snapshot yet.
    let safe_ids: Vec<_> = ids
        .iter()
        .filter(|id| {
            !s.family_busy(id) && s.family_queued(id) == 0 && s.family_requests(id) == (None, None)
        })
        .cloned()
        .collect();
    let task = Arc::new(());
    change(s).archiving = Some(task.clone());
    tx.instant();
    s.job(move |server| {
        use redcode::agents_hub::operations::{Bulk, eligible};
        let mut done = Vec::new();
        if redcode::same_server(server, &origin) {
            let read = |path: &str| {
                server
                    .get_within(path, Duration::from_secs(12))
                    .unwrap_or(Value::Null)
            };
            let sessions = read("/api/session?archived=exclude&limit=500");
            let attention = read("/api/attention");
            let active = read("/api/session/active");
            let allowed = eligible(Bulk::Archive, &safe_ids, &sessions, &active, &attention);
            for id in &ids {
                if !allowed.contains(id) {
                    continue;
                }
                let path = format!("/api/session/{id}/archive");
                if server
                    .call("POST", &path, Some(serde_json::json!({"archived":true})))
                    .is_ok()
                {
                    done.push(id.clone());
                }
            }
        }
        Box::new(move |s, tx| {
            if !current(s)
                .and_then(|m| m.archiving.as_ref())
                .is_some_and(|t| Arc::ptr_eq(t, &task))
            {
                return;
            }
            change(s).archiving = None;
            if !s
                .live_server_ref()
                .is_some_and(|v| redcode::same_server(v, &origin))
            {
                return;
            }
            for id in &done {
                let pin = crate::tabs::pins::PinRef::new(
                    crate::servers::runtime::active(s).clone(),
                    id.clone(),
                );
                if crate::tabs::pins::state(s).doc.is_pinned(&pin) {
                    crate::tabs::pins::update(s, |doc| doc.unpin(&pin));
                }
                if s.session(id).is_some_and(|session| !session.is_archived()) {
                    s.apply_confirmed_archive(id, tx);
                }
            }
            let pending: Vec<_> = ids
                .iter()
                .filter(|id| !done.contains(id))
                .map(|id| {
                    s.session(id)
                        .map(|info| info.title.to_string())
                        .unwrap_or_else(|| id.clone())
                })
                .collect();
            let m = change(s);
            m.selecting = !pending.is_empty();
            m.message = if pending.is_empty() {
                None
            } else {
                Some(format!(
                    "Could not archive {}. Check activity or retry.",
                    pending.join(", ")
                ))
            };
            tx.instant();
        })
    });
}

pub(super) fn message(s: &App, p: &Pal) -> Option<El> {
    let m = current(s)?;
    let label = if m.archiving.is_some() {
        "Checking activity and archiving…"
    } else {
        m.message.as_deref()?
    };
    Some(
        text(label.to_owned())
            .key("redcode-batch-result")
            .font(TextStyle::new(CAPTION, 500.))
            .color(p.muted)
            .wrap(),
    )
}

struct Member {
    id: String,
    parent: Option<String>,
    title: String,
    details: String,
    waiting: bool,
    running: bool,
}
fn array(value: &Value) -> &[Value] {
    value
        .get("data")
        .unwrap_or(value)
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[])
}
fn collect(sessions: &Value, attention: &Value, active: &Value) -> Vec<Member> {
    let waiting: HashSet<_> = array(attention)
        .iter()
        .filter_map(|a| a["session"]["id"].as_str())
        .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in array(sessions)
        .iter()
        .chain(array(attention).iter().map(|a| &a["session"]))
    {
        let Some(id) = item["id"].as_str().filter(|v| !v.is_empty()) else {
            continue;
        };
        if !item["time"]["archived"].is_null() || !seen.insert(id) {
            continue;
        }
        out.push(Member {
            id: id.to_owned(),
            parent: item["parentID"].as_str().map(str::to_owned),
            title: item["title"]
                .as_str()
                .filter(|t| !t.is_empty())
                .unwrap_or(id)
                .to_owned(),
            details: format!(
                "{} {}",
                item["agent"].as_str().unwrap_or_default(),
                item["location"]["directory"].as_str().unwrap_or_default()
            ),
            waiting: waiting.contains(id),
            running: active.get("data").unwrap_or(active).get(id).is_some(),
        });
    }
    out
}

// A delegate may not have a loaded tab. Resolve the attention snapshot against
// its own family tree, without launching a pair of extra requests per session.
fn pending_roots(members: &[Member]) -> HashSet<String> {
    let by_id: HashMap<_, _> = members.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut roots = HashSet::new();
    for member in members.iter().filter(|m| m.waiting) {
        let mut current = member;
        let mut seen = HashSet::new();
        while seen.insert(current.id.as_str()) {
            let Some(parent) = current.parent.as_deref() else {
                roots.insert(current.id.clone());
                break;
            };
            let Some(next) = by_id.get(parent) else { break };
            current = next;
        }
    }
    roots
}

pub(crate) fn family_attention(s: &App) -> Option<&HashSet<String>> {
    current(s)
        .filter(|m| top_tabs() && m.children.is_some())
        .map(|m| &m.pending_roots)
}

fn load(s: &mut App, tx: &mut Tx) {
    let ticket = Arc::new(());
    let menu = change(s);
    menu.ticket = Some(ticket.clone());
    menu.failure = false;
    menu.limit = PAGE;
    tx.instant();
    s.job(move |server| {
        let read = |path: &str| {
            server
                .get_within(path, Duration::from_secs(12))
                .unwrap_or(Value::Null)
        };
        let sessions = read("/api/session?archived=exclude&order=desc&limit=500");
        let attention = read("/api/attention");
        let active = read("/api/session/active");
        let failure = [&sessions, &attention, &active].iter().any(|v| {
            v.is_null()
                || v.get("unavailable")
                    .is_some_and(|list| list.as_array().is_none_or(|items| !items.is_empty()))
        });
        let members = collect(&sessions, &attention, &active);
        let pending = pending_roots(&members);
        Box::new(move |s, tx| {
            if !current(s)
                .and_then(|m| m.ticket.as_ref())
                .is_some_and(|v| Arc::ptr_eq(v, &ticket))
            {
                return;
            }
            let m = change(s);
            m.pending_roots = pending;
            m.families = members;
            m.failure = failure;
            m.ticket = None;
            tx.instant();
        })
    });
}

// Keep ancestor context, including nested delegates. Stop on truncated families and cycles.
fn matching<'a>(all: &'a [Member], query: &str) -> Vec<(&'a Member, usize)> {
    let lookup: HashMap<_, _> = all.iter().map(|v| (v.id.as_str(), v)).collect();
    let mut included = HashSet::new();
    let mut ordered = Vec::new();
    for member in all.iter().filter(|m| m.parent.is_some()) {
        let mut chain = vec![member];
        let mut seen = HashSet::from([member.id.as_str()]);
        let mut node = member;
        while let Some(parent) = node.parent.as_deref().and_then(|p| lookup.get(p)).copied() {
            if !seen.insert(&parent.id) {
                break;
            }
            chain.push(parent);
            node = parent;
        }
        let label = format!("{} {} {}", node.title, member.title, member.details).to_lowercase();
        if !query.split_whitespace().all(|word| label.contains(word)) {
            continue;
        }
        for item in chain.into_iter().rev() {
            if included.insert(item.id.as_str()) {
                ordered.push(item);
            }
        }
    }
    // A later sibling can arrive after another root. Keep each family contiguous.
    let mut children: HashMap<&str, Vec<&Member>> = HashMap::new();
    for &item in &ordered {
        if let Some(parent) = item.parent.as_deref() {
            children.entry(parent).or_default().push(item);
        }
    }
    let mut rows = Vec::with_capacity(ordered.len());
    for root in ordered {
        if !included.contains(root.id.as_str()) {
            continue;
        }
        let mut stack = vec![(root, 0)];
        while let Some((item, depth)) = stack.pop() {
            if !included.remove(item.id.as_str()) {
                continue;
            }
            rows.push((item, depth));
            if let Some(kids) = children.get(item.id.as_str()) {
                stack.extend(kids.iter().rev().map(|&kid| (kid, depth + 1)));
            }
        }
    }
    rows
}

pub(crate) fn family_list(s: &App, p: &Pal) -> El {
    let m = current(s).unwrap();
    let query = m.children.as_ref().unwrap().text.to_lowercase();
    let matches = matching(&m.families, &query);
    let mut content = col().w_full().gap(GAP);
    let note = if m.ticket.is_some() {
        Some("Loading subagents…")
    } else if m.failure {
        Some("Some sessions could not load. Refresh to retry.")
    } else if matches.is_empty() {
        Some("No matching subagents")
    } else {
        None
    };
    if let Some(note) = note {
        content = content.child(
            text(note)
                .font(TextStyle::new(CAPTION, 400.))
                .color(p.muted)
                .wrap(),
        );
    }
    for (member, depth) in matches.iter().take(m.limit) {
        let id = member.id.clone();
        let title = member.title.clone();
        let mut item = col()
            .key(format!("redcode-member-{id}"))
            .role("button")
            .label(title.clone())
            .w_full()
            .pl(INSET + INSET * (*depth).min(4) as f32)
            .pr(GAP)
            .py(GAP)
            .radius(RADIUS)
            .focus_inset(p)
            .hover(p.hover)
            .press(p.pressed)
            .help(format!("{}\n{}", title, member.details))
            .on_press(move |s: &mut App, tx: &mut Tx| s.open(&id, tx))
            .child(
                text(title)
                    .font(TextStyle::new(
                        BODY,
                        if member.parent.is_none() { 600. } else { 400. },
                    ))
                    .color(p.text)
                    .truncate(),
            );
        if member.waiting || member.running {
            item = item.child(
                text(if member.waiting {
                    "Needs input"
                } else {
                    "Running"
                })
                .font(TextStyle::new(CAPTION, 500.))
                .color(if member.waiting { p.warning } else { p.muted }),
            );
        }
        content = content.child(item);
    }
    if matches.len() > m.limit {
        content = content.child(tab(p, "redcode-family-more", "Show more", false).on_press(
            |s: &mut App, tx: &mut Tx| {
                change(s).limit += PAGE;
                tx.instant()
            },
        ));
    }
    session_view::scroller::scroller("redcode-family-scroll").build::<App>(
        p,
        col().w_full().grow(1.).shrink().min_h(0.),
        content,
    )
}
