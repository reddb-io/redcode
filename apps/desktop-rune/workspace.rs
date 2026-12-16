//! Native browser tabs live outside the persisted session list and never create a draft.
use super::*;
use crate::palette::Pal;
use browser_tabs::Tabs;

#[derive(Default)]
struct Workspace {
    tabs: Tabs,
    route: crate::Route,
    last: usize,
}
static BROWSER: Slot<Workspace> = Slot::new();
fn state(s: &App) -> &Workspace {
    s.kernel.slots.get(&BROWSER)
}
fn change(s: &mut App) -> &mut Workspace {
    s.kernel.slots.get_mut(&BROWSER)
}

pub(super) fn register(b: &mut KernelBuilder<App>) {
    b.register_slot(&BROWSER);
    b.add_command(
        CommandEntry::<App>::new("redcode.browser", "New browser tab", 42, open)
            .section("navigation"),
    );
    b.schedule(
        crate::tick::stage::INGEST_SERVERS,
        "redcode.workspace.sync",
        |s, _, tx| {
            if active(s) && (state(s).route != *s.route || s.settings_open()) {
                leave(s);
                tx.instant();
            }
            false
        },
    )
    .after("launch.poll");
}
pub(crate) fn active(s: &App) -> bool {
    state(s).tabs.current().is_some()
}
pub(crate) fn leave(s: &mut App) {
    agents_hub::leave(s);
    if active(s) {
        change(s).tabs.leave()
    }
}
pub(crate) fn close_active(s: &mut App, tx: &mut Tx) -> bool {
    if let Some(id) = state(s).tabs.current() {
        change(s).tabs.close(id);
        tx.instant();
        return true;
    }
    false
}
pub(super) fn open(s: &mut App, tx: &mut Tx) {
    s.close_picker(false);
    let route = (*s.route).clone();
    let ws = change(s);
    match ws.tabs.open(None) {
        Ok(()) => {
            ws.route = route;
            ws.last = ws.tabs.current().unwrap();
            agents_hub::leave(s);
            close(s, tx);
            s.composer.focused = false;
            tx.instant();
        }
        Err(msg) => {
            if let Some(d) = edit(s) {
                d.note = msg.into();
            } else {
                crate::status_toast::say(s, msg, "");
            }
            tx.instant();
        }
    }
}
fn choose(s: &mut App, id: usize, tx: &mut Tx) {
    agents_hub::leave(s);
    let route = (*s.route).clone();
    let ws = change(s);
    ws.route = route;
    ws.last = id;
    ws.tabs.select(id);
    s.composer.focused = false;
    tx.instant();
}
pub(crate) fn strip(s: &App, p: &Pal) -> Option<El> {
    let ws = state(s);
    let ids = ws.tabs.ids().collect::<Vec<_>>();
    let last = ids.last().copied()?;
    let id = if ids.contains(&ws.last) {
        ws.last
    } else {
        last
    };
    let kit = &opencode_ui::palette::kit(p);
    let ghost = rune_kit::ButtonVariant::Ghost;
    let variant = if active(s) {
        rune_kit::ButtonVariant::Neutral
    } else {
        ghost
    };
    let name = if ids.len() == 1 {
        "Browser".to_string()
    } else {
        format!("Browser {id}")
    };
    let mut bar = row().center_y().gap(2.).child(
        widgets::button(name, variant)
            .on_press(move |s: &mut App, tx: &mut Tx| choose(s, id, tx))
            .build(kit)
            .key("workspace-browser"),
    );
    if ids.len() > 1 {
        let next = ids[(ids.iter().position(|v| *v == id).unwrap() + 1) % ids.len()];
        bar = bar.child(
            widgets::button("›", ghost)
                .on_press(move |s: &mut App, tx: &mut Tx| choose(s, next, tx))
                .build(kit)
                .key("workspace-next")
                .help("Next browser tab"),
        );
    }
    Some(
        bar.child(
            widgets::button("×", ghost)
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    change(s).tabs.close(id);
                    tx.instant();
                })
                .build(kit)
                .key("workspace-close")
                .help("Close browser tab"),
        ),
    )
}

pub(crate) fn body(s: &App, cx: &mut Cx<App>, p: &Pal, covered: bool) -> Option<El> {
    if agents_hub::shown(s) {
        return Some(agents_hub::body(s, cx, p));
    }
    let tab = state(s).tabs.surface()?;
    if s.settings_open() || state(s).route != *s.route {
        tab.hide();
        return None;
    }
    let frame = cx.layout_with("panel-body", |r| [r[0], r[1], r[2], r[3]]);
    let viewport = cx.layout_size("zoom");
    let status = if covered || s.kernel.overlays.top().is_some() {
        tab.hide();
        "Browser paused"
    } else if let (Some(bounds), Some(size)) = (frame, viewport)
        && !tab.place(bounds, size)
    {
        "Browser unavailable. Close the tab and try again."
    } else {
        "Opening browser…"
    };
    Some(
        col()
            .key("workspace-browser-body")
            .w_full()
            .grow(1.)
            .child(text(status).color(p.text)),
    )
}
