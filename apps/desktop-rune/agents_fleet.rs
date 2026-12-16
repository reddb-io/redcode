//! Multi-session actions are constrained to the visible, reviewed targets.
use super::*;
use crate::tabs::{
    actions::NavSurface,
    pins::{self, PinRef},
};
use controls::{button, detail};
use std::collections::BTreeSet;

pub(super) fn id(item: &Entry) -> Option<String> {
    item.actions.iter().find_map(|(_, a)| match a {
        Action::Open(id) => Some(id.clone()),
        _ => None,
    })
}

fn visible(h: &Hub) -> Vec<String> {
    let Some(f) = h.filters.get(&View::Sessions) else {
        return vec![];
    };
    let query = f.text.text.to_lowercase();
    h.report
        .entries
        .iter()
        .filter(|e| {
            (!f.attention || e.attention) && query.split_whitespace().all(|q| e.index.contains(q))
        })
        .take(f.limit)
        .filter_map(id)
        .collect()
}
fn pinned(s: &App, id: &str) -> bool {
    let here = crate::servers::runtime::active(s).clone();
    if s.nav_surface() == NavSurface::Recent {
        s.project_state
            .recent
            .pins
            .contains(&crate::projects::sidebar::recent_key(here.as_str(), id))
    } else {
        pins::state(s).doc.is_pinned(&PinRef::new(here, id))
    }
}
fn set_pins(s: &mut App, ids: &[String], pin: bool, tx: &mut Tx) {
    if !shown(s) || !current(s) || state(s).sending || state(s).section != View::Sessions {
        return;
    }
    let here = crate::servers::runtime::active(s).clone();
    if s.nav_surface() == NavSurface::Recent {
        for id in ids {
            let key = crate::projects::sidebar::recent_key(here.as_str(), id);
            if pin {
                if !s.project_state.recent.pins.contains(&key) {
                    s.project_state.recent.pin(key);
                }
            } else {
                s.project_state.recent.unpin(&key);
            }
        }
    } else {
        pins::update(s, |doc| {
            let mut changed = false;
            for id in ids {
                let target = PinRef::new(here.clone(), id.clone());
                changed |= if pin {
                    doc.pin(target)
                } else {
                    doc.unpin(&target)
                };
            }
            changed
        });
    }
    change(s).notice = if pin {
        "Selected sessions pinned."
    } else {
        "Selected sessions unpinned."
    }
    .into();
    tx.instant();
}
pub(super) fn toolbar(p: &Pal, h: &Hub, s: &App) -> El {
    let mut bar = row()
        .key("agents-fleet-tools")
        .w_full()
        .gap(kit::GAP)
        .flex_wrap()
        .center_y();
    if let Some((op, ids)) = &h.bulk.review {
        let mut summary = col()
            .key("agents-bulk-review")
            .w_full()
            .gap(kit::GAP)
            .child(detail(
                p,
                format!(
                    "{} {} selected · Ineligible sessions will be skipped",
                    op.label(),
                    ids.len()
                ),
            ));
        if h.sending {
            return summary.child(detail(p, "Checking current activity and applying changes…"));
        }
        bar = bar
            .child(button(
                p,
                "agents-bulk-confirm",
                format!("Confirm {}", op.label().to_lowercase()),
                true,
                execute,
            ))
            .child(button(p, "agents-bulk-cancel", "Cancel", false, |s, tx| {
                change(s).bulk.review = None;
                tx.instant();
            }));
        summary = summary.child(bar);
        for target in ids {
            let title = h
                .report
                .entries
                .iter()
                .find(|e| id(e).as_ref() == Some(target))
                .map_or("Session", |e| e.title.as_str());
            summary = summary
                .child(detail(p, format!("{title} · {target}")).key(format!("review-{target}")));
        }
        return summary;
    }
    bar = bar.child(button(
        p,
        "agents-bulk",
        if h.picking { "Done" } else { "Select sessions" },
        h.picking,
        |s, tx| {
            let h = change(s);
            h.picking = !h.picking;
            h.bulk = Default::default();
            h.notice.clear();
            tx.instant();
        },
    ));
    if !h.picking {
        return bar;
    }
    let ids = visible(h);
    let count = ids.iter().filter(|id| h.bulk.ids.contains(*id)).count();
    bar = bar
        .child(button(
            p,
            "agents-bulk-visible",
            "Select visible",
            false,
            |s, tx| {
                let h = change(s);
                let ids = visible(h);
                h.bulk.ids.extend(ids);
                tx.instant();
            },
        ))
        .child(button(p, "agents-bulk-clear", "Clear", false, |s, tx| {
            change(s).bulk.ids.clear();
            tx.instant();
        }))
        .child(detail(
            p,
            format!("{count} visible · {} selected", h.bulk.ids.len()),
        ));
    if count > 0 {
        let targets = ids
            .into_iter()
            .filter(|id| h.bulk.ids.contains(id))
            .collect::<Vec<_>>();
        let pin = targets.iter().any(|id| !pinned(s, id));
        bar = bar.child(button(
            p,
            "agents-bulk-pin",
            if pin { "Pin" } else { "Unpin" },
            false,
            move |s, tx| set_pins(s, &targets, pin, tx),
        ));
        for op in [Bulk::Archive, Bulk::Interrupt] {
            bar = bar.child(button(
                p,
                format!("agents-bulk-{}", op.label().to_lowercase()),
                op.label(),
                false,
                move |s, tx| {
                    let h = change(s);
                    let ids = visible(h);
                    h.bulk.prepare(op, &ids);
                    h.notice.clear();
                    h.ticket = None;
                    tx.scroll_to_instant("agents-scroll", 0., 0.);
                    tx.instant();
                },
            ));
        }
    }
    bar
}

fn execute(s: &mut App, tx: &mut Tx) {
    if !shown(s) || !current(s) || state(s).sending {
        return;
    }
    let Some(origin) = s.live_server_cloned() else {
        return;
    };
    let Some((op, ids)) = state(s).bulk.review.clone() else {
        return;
    };
    let ticket = Arc::new(());
    let h = change(s);
    h.sending = true;
    h.ticket = Some(ticket.clone());
    tx.instant();
    s.job(move |server| {
        let mut done = BTreeSet::new();
        if same_server(&server, &origin) {
            let read = |path: &str| {
                server
                    .get_within(path, Duration::from_secs(6))
                    .unwrap_or(Value::Null)
            };
            let sessions = read("/api/session?archived=exclude&limit=500");
            let active = read("/api/session/active");
            let attention = if op == Bulk::Archive {
                read("/api/attention")
            } else {
                Value::Null
            };
            for id in operations::eligible(op, &ids, &sessions, &active, &attention) {
                let (action, payload) = match op {
                    Bulk::Archive => ("archive", Some(json!({"archived":true}))),
                    Bulk::Interrupt => ("interrupt", None),
                };
                if let Ok(result) =
                    server.write("POST", &format!("/api/session/{id}/{action}"), payload)
                    && result != false
                    && result["data"] != false
                    && (op != Bulk::Interrupt || result["interrupted"] == true)
                {
                    done.insert(id);
                }
            }
        }
        Box::new(move |s, tx| {
            if !accepts(s, &ticket) {
                return;
            }
            let h = change(s);
            h.sending = false;
            h.ticket = None;
            h.notice = h.bulk.finish(&done);
            load_view(s, tx, false);
        })
    });
}
