//! Native Rune adapter for the Redcode desktop rail and session panel.
#[path = "session_sidebar.rs"]
pub(crate) mod sessions;
use super::desktop_navigation::{AGENTS, HELP, HOME, LABELS, SERVER, SETTINGS, SUPPORT_URL};
use super::navigation_tokens::*;
use super::sidebar::recent_view::{self, GroupBy};
use super::*;
use crate::settings::pages::Page;
use crate::shell::commands::redcode;

static ICONS: [Icon; LABELS.len()] = [
    Icon::svg("redcode-home", include_str!("home.svg")),
    Icon::svg("redcode-server", include_str!("server.svg")),
    Icon::svg("redcode-activity", include_str!("activity.svg")),
    Icon::svg("redcode-settings", include_str!("settings.svg")),
    Icon::svg("redcode-help", include_str!("help.svg")),
];
static HIDE: Icon = Icon::svg("redcode-hide", include_str!("chevron-left.svg"));
static SHOW: Icon = Icon::svg("redcode-show", include_str!("chevron-right.svg"));
static ADD: Icon = Icon::svg("redcode-add", include_str!("plus.svg"));
static OPTIONS: Icon = Icon::svg("redcode-options", include_str!("sliders-horizontal.svg"));

pub(super) fn top_tabs() -> bool {
    chrome().layout == crate::layout_state::TabLayout::Horizontal
}

fn tone(p: &Pal, pair: [&str; 2], fallback: Color) -> Color {
    if p.forced {
        return fallback;
    }
    rune::color::hex(pair[p.dark as usize]).unwrap_or(fallback)
}

pub(super) fn panel_color(p: &Pal) -> Color {
    tone(p, SUNKEN, p.bg_deep)
}

fn selected(s: &App) -> Option<usize> {
    if redcode::agents_open(s) {
        Some(AGENTS)
    } else if s.settings_open() {
        Some(
            if s.kernel.slots.get(&crate::settings::SETTINGS_PAGES).page == Page::Servers {
                SERVER
            } else {
                SETTINGS
            },
        )
    } else if s.route == Route::Home && !redcode::workspace::active(s) {
        Some(HOME)
    } else {
        None
    }
}

fn navigate(s: &mut App, id: usize, tx: &mut Tx) {
    match id {
        HOME => s.go_home(tx),
        AGENTS => redcode::agents_hub::enter(s, tx),
        SETTINGS | SERVER => {
            redcode::workspace::leave(s);
            let page = if id == SERVER {
                Page::Servers
            } else {
                Page::General
            };
            if s.settings_open() {
                s.open_settings_page(page, tx);
            } else {
                s.open_settings_at(page);
                tx.instant();
            }
        }
        HELP => {
            crate::open_in::open_external(tx, SUPPORT_URL);
        }
        _ => {}
    }
}

pub(super) fn rail(s: &App, p: &Pal) -> El {
    let active = selected(s);
    let ink = tone(p, INK, p.text);
    let muted = tone(p, MUTED, p.faint);
    let mut items = col()
        .key("redcode-rail-items")
        .w_full()
        .gap(GAP)
        .px(GAP)
        .py(INSET);
    for (id, key) in [
        "home",
        "redcode-server",
        "redcode-agents",
        "redcode-settings",
        "redcode-help",
    ]
    .into_iter()
    .enumerate()
    {
        let (count, detail) = match id {
            HOME => (s.pending.len(), "pending requests"),
            AGENTS => (s.running.len(), "running agents"),
            _ => (0, ""),
        };
        let name = LABELS[id];
        let label = if count == 0 {
            name.to_owned()
        } else {
            format!("{name}, {count} {detail}")
        };
        let current = active == Some(id);
        let color = if current { ink } else { muted };
        let mut tile = col()
            .key(key)
            .role("button")
            .label(label.clone())
            .help(label)
            .size(TILE, TILE_HEIGHT)
            .gap(GAP)
            .radius(RADIUS)
            .center()
            .focus_inset(p)
            .hover(tone(p, HOVER, p.hover))
            .press(p.pressed)
            .on_press(move |s: &mut App, tx: &mut Tx| navigate(s, id, tx))
            .child(icon(&ICONS[id], ICON_LG).color(color))
            .child(
                text(name)
                    .font(TextStyle::new(CAPTION, if current { 600.0 } else { 500.0 }))
                    .color(color),
            );
        if current {
            tile = tile.fill(tone(p, SELECTED, p.pressed));
        }
        if id == HOME {
            tile = tile.help_keys(crate::keymap::Bind::Home.keycaps());
        } else if id == SETTINGS {
            tile = tile.help_keys(crate::keymap::Bind::Settings.keycaps());
        }
        if count != 0 {
            let number = if count > 99 {
                "99+".into()
            } else {
                count.to_string()
            };
            tile = tile.child(
                el().key("count")
                    .absolute(TILE - TARGET - GAP, GAP)
                    .min_w(ICON_LG)
                    .h(ICON_LG)
                    .px(GAP)
                    .radius(ICON_LG / 2.0)
                    .fill(ink)
                    .center()
                    .child(
                        text(number)
                            .font(TextStyle::new(CAPTION, 600.0))
                            .color(tone(p, CANVAS, p.faint)),
                    ),
            );
        }
        items = items.child(tile);
    }
    let surface = col()
        .key("redcode-primary-rail")
        .role("navigation")
        .label("Navigation")
        .w_full()
        .grow(1.0)
        .shrink()
        .min_h(0.0)
        .fill(tone(p, NAVIGATION, p.hover));
    col()
        .key("redcode-rail-slot")
        .w(RAIL)
        .h_full()
        .pt(chrome().row_h)
        .child(
            session_view::scroller::scroller("redcode-rail-scroll").build::<App>(p, surface, items),
        )
}

// The two negative margins center the hit target on the moving divider. The menu owns
// width and motion, so dragging the divider never needs a second animation or a layout read.
pub(super) fn edge(s: &App, p: &Pal) -> El {
    let open = *s.sidebar_open;
    let (label, glyph) = if open {
        ("Hide sessions", &HIDE)
    } else {
        ("Show sessions", &SHOW)
    };
    el().key("sidebar-toggle")
        .role("button")
        .label(label)
        .expanded(open)
        .help(label)
        .help_keys(crate::keymap::Bind::Sidebar.keycaps())
        .ml(-TARGET / 2.0)
        .mr(-TARGET / 2.0)
        .mt(chrome().row_h + INSET)
        .size(TARGET, TARGET)
        .paint_order(2)
        .center()
        .radius(TARGET / 2.0)
        .fill(tone(p, RAISED, p.hover))
        .border(1.0, tone(p, BORDER, p.faint))
        .focus_inset(p)
        .hover(tone(p, HOVER, p.hover))
        .press(p.pressed)
        .on_press(|s: &mut App, tx: &mut Tx| {
            s.toggle_sidebar(tx);
        })
        .child(icon(glyph, ICON_SM).color(tone(p, INK, p.text)))
}

fn action(p: &Pal, key: &'static str, name: &'static str, glyph: &'static Icon) -> El {
    el().key(key)
        .role("button")
        .label(name)
        .help(name)
        .size(CONTROL, CONTROL)
        .center()
        .radius(RADIUS)
        .focus_inset(p)
        .hover(p.hover)
        .press(p.pressed)
        .child(icon(glyph, ICON_MD).color(p.text))
}

pub(super) fn session_header(s: &App, p: &Pal) -> El {
    const MENU: &str = "redcode-session-options";
    let group = recent_view::current(s).group_by;
    let by = |key: &'static str, name: &'static str, mode| {
        let active = !sessions::delegates(s) && group == mode;
        let button = el()
            .key(key)
            .role("button")
            .label(name)
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h(CONTROL)
            .radius(RADIUS)
            .center()
            .focus_inset(p)
            .hover(p.hover)
            .press(p.pressed)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                if sessions::delegates(s) {
                    sessions::dismiss(s, tx);
                }
                recent_view::update(s, |v| v.group_by = mode);
                tx.instant();
            })
            .child(
                text(name)
                    .font(TextStyle::new(CAPTION, 500.0))
                    .color(if active { p.text } else { p.faint })
                    .truncate(),
            );
        if active {
            button.fill(tone(p, SELECTED, p.pressed))
        } else {
            button
        }
    };
    col()
        .key("redcode-session-header")
        .w_full()
        .gap(GAP)
        .mt(INSET)
        .mb(INSET)
        .child(
            row()
                .w_full()
                .h(EDGE)
                .center_y()
                .pr(TARGET / 2.0)
                .child(sessions::field(s, p))
                .child(
                    action(
                        p,
                        "redcode-search",
                        "Search sessions",
                        &ic::MAGNIFYING_GLASS,
                    )
                    .help_keys(crate::keymap::Bind::SessionSearch.keycaps())
                    .on_press(|s: &mut App, tx: &mut Tx| {
                        s.close_settings();
                        s.open_session_search(tx);
                    }),
                )
                .child(action(p, MENU, "Session view options", &OPTIONS).on_press(
                    |s: &mut App, tx: &mut Tx| recent_view::open_menu(s, MENU.to_owned(), tx),
                ))
                .child(
                    action(p, "redcode-new-session", "New session", &ADD)
                        .help_keys(crate::keymap::Bind::TabNew.keycaps())
                        .preserve_focus_on_press(true)
                        .on_press(|s: &mut App, tx: &mut Tx| s.new_session(tx))
                        .on_secondary_press(|s: &mut App, press, tx| {
                            crate::recently_closed::open(s, press, tx)
                        }),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(GAP)
                .pr(GAP)
                .child(by("redcode-by-attention", "By attention", GroupBy::Status))
                .child(by("redcode-by-project", "By project", GroupBy::Project)),
        )
        .child(sessions::controls(s, p))
        .children(sessions::message(s, p))
}
