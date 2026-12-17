//! Settings → Usage reporting. Reuse the selected host, including when the current project is elsewhere.
use super::{BODY, NAME, Page, catalog, header_with, page, servers};
use crate::{
    host::SettingsHost,
    jobs::{SettingsJob, SettingsRequest},
};
use opencode_kit::servers::ServerKey;
use opencode_ui::{
    palette::{Pal, kit},
    widgets::button,
};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::ButtonVariant;
use serde_json::Value;
#[path = "usage_reporting.rs"]
pub mod contract;
use super::scale;
use contract::Snapshot;

#[derive(Default)]
pub struct State {
    pub snapshot: Option<Snapshot>,
    server: Option<ServerKey>,
    seq: u64,
    busy: bool,
    note: &'static str,
    enabled: bool,
    transport: &'static str,
    fields: [TextEdit; 3],
}
impl State {
    pub fn clear(&mut self) {
        *self = Self {
            seq: self.seq.wrapping_add(1),
            ..Self::default()
        };
    }
    pub fn blur(&mut self) {
        for field in &mut self.fields {
            field.focused = false;
        }
    }
}
#[derive(Clone)]
pub enum Action {
    Load,
    Save(Value),
    Flush,
    Retry(String, bool),
}
impl std::fmt::Debug for Action {
    fn fmt(&self, fmt: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt.write_str(match self {
            Self::Load => "Load",
            Self::Save(_) => "Save",
            Self::Flush => "Flush",
            Self::Retry(..) => "Retry",
        })
    }
}
impl Action {
    pub fn execute(self, srv: &opencode_kit::client::Server) -> Option<Snapshot> {
        let raw = match self {
            Self::Load => srv.call("GET", "/api/usage-reporter", None),
            Self::Save(value) => srv.call("PUT", "/api/usage-reporter", Some(value)),
            Self::Flush => srv.call("POST", "/api/usage-reporter/flush", None),
            Self::Retry(id, current) => {
                let dest = if current { "current" } else { "original" };
                let id = opencode_search::query::percent_encode(&id);
                srv.call(
                    "POST",
                    &format!("/api/usage-reporter/deliveries/{id}/retry?destination={dest}"),
                    None,
                )
            }
        }
        .ok()?;
        Snapshot::read(&raw)
    }
}
fn start(host: &mut dyn SettingsHost, action: Action) {
    let server = host.settings_pages().server.key.clone();
    let st = &host.settings_pages().reporting;
    if st.busy {
        return;
    }
    if !matches!(action, Action::Load)
        && (!host.can_write() || st.server.as_ref() != Some(&server) || st.snapshot.is_none())
    {
        return;
    }
    let st = &mut host.settings_pages_mut().reporting;
    st.server = Some(server.clone());
    st.busy = true;
    st.note = "";
    st.seq = st.seq.wrapping_add(1);
    let seq = st.seq;
    host.spawn_job(SettingsJob::ForServer {
        server: server.clone(),
        request: SettingsRequest::Reporting {
            server,
            seq,
            action,
        },
    });
}
pub fn load(host: &mut dyn SettingsHost) {
    host.settings_pages_mut().reporting.clear();
    start(host, Action::Load)
}
pub fn apply(
    host: &mut dyn SettingsHost,
    server: ServerKey,
    seq: u64,
    replace: bool,
    result: Option<Snapshot>,
) {
    let pages = host.settings_pages_mut();
    if pages.page != Page::Reporting || pages.server.key != server {
        return;
    }
    let st = &mut pages.reporting;
    if st.seq != seq || st.server.as_ref() != Some(&server) {
        return;
    }
    st.busy = false;
    let Some(snapshot) = result else {
        st.note = if st.snapshot.is_none() {
            "Usage reporting is unavailable on this server. Try refreshing."
        } else {
            "The server did not confirm this change. Check the settings and try again."
        };
        return;
    };
    if replace {
        st.enabled = snapshot.enabled;
        st.transport = snapshot.transport;
        st.fields = [
            TextEdit::new(&snapshot.url),
            TextEdit::new(&snapshot.queue),
            TextEdit::new(""),
        ];
    }
    st.note = if st.snapshot.is_some() {
        "Reporting updated."
    } else {
        ""
    };
    st.snapshot = Some(snapshot);
}
fn save(host: &mut dyn SettingsHost) {
    let st = &host.settings_pages().reporting;
    match contract::configuration(
        st.enabled,
        st.transport,
        &st.fields[0].text,
        &st.fields[1].text,
        &st.fields[2].text,
    ) {
        Ok(payload) => start(host, Action::Save(payload)),
        Err(message) => host.settings_pages_mut().reporting.note = message,
    }
}
fn field<H: SettingsHost + 'static>(
    host: &H,
    p: &Pal,
    index: usize,
    key: &'static str,
    label: &'static str,
) -> El {
    let state = &host.settings_pages().reporting;
    let editor = opencode_ui::style::field(&state.fields[index], BODY)
        .key(key)
        .single_line()
        .spellcheck(false)
        .w_full()
        .min_w(0.)
        .color(p.text)
        .caret(p.text, p.selection)
        .selection_style(p.field_selection)
        .label(label)
        .on_edit(move |s: &mut H| &mut s.settings_pages_mut().reporting.fields[index]);
    let editor = if index == 2 { editor.secure() } else { editor };
    col()
        .w_full()
        .gap(scale::GAP)
        .child(text(label).color(p.muted).font(NAME))
        .child(
            row()
                .w_full()
                .center_y()
                .h(scale::CONTROL)
                .px(scale::INSET)
                .radius(scale::RADIUS)
                .border(0.5, p.border_muted)
                .fill(p.layer2)
                .child(editor),
        )
}
fn action<H: SettingsHost + 'static>(
    p: &Pal,
    key: &str,
    label: &str,
    f: impl Fn(&mut H) + 'static,
) -> El {
    button(label.to_owned(), ButtonVariant::Neutral)
        .on_press(move |s: &mut H, tx: &mut Tx| {
            f(s);
            tx.instant();
        })
        .build(&kit(p))
        .key(key.to_owned())
}
pub fn view<H: SettingsHost + opencode_ui::popup::PopupHost + 'static>(host: &H, p: &Pal) -> El {
    let st = &host.settings_pages().reporting;
    let head = header_with(
        p,
        "Usage reporting",
        contract::PRIVACY,
        servers::switcher(host, p),
    );
    let mut content = col().w_full().gap(scale::INSET);
    if st.busy {
        content = content.child(text("Updating usage reporting…").font(BODY).color(p.muted));
    }
    if !st.note.is_empty() {
        content = content.child(text(st.note).font(BODY).color(p.text));
    }
    if !st.busy {
        content = content.child(action::<H>(p, "report-refresh", "Refresh", |s| load(s)));
    }
    if let Some(snap) = st
        .snapshot
        .as_ref()
        .filter(|_| st.server.as_ref() == Some(&host.settings_pages().server.key))
    {
        content = content.child(text(snap.summary()).font(NAME).color(p.text));
        if !st.busy && host.can_write() {
            let toggle = crate::rows::switch(p, "report-enabled", st.enabled)
                .label("Enable reporting")
                .on_press(|s: &mut H, tx: &mut Tx| {
                    let state = &mut s.settings_pages_mut().reporting;
                    state.enabled = !state.enabled;
                    tx.instant();
                });
            let mut form = col().w_full().py(scale::INSET).gap(scale::INSET).child(
                row()
                    .center_y()
                    .gap(scale::INSET)
                    .child(toggle)
                    .child(text("Enable reporting").font(NAME).color(p.text)),
            );
            let mut transport = row().center_y().gap(scale::GAP);
            for (id, label) in [("webhook", "Webhook"), ("reddb", "RedDB")] {
                let kind = if st.transport == id {
                    ButtonVariant::Neutral
                } else {
                    ButtonVariant::GhostMuted
                };
                transport = transport.child(
                    button(label, kind)
                        .on_press(move |s: &mut H, tx: &mut Tx| {
                            s.settings_pages_mut().reporting.transport = id;
                            tx.instant();
                        })
                        .build(&kit(p))
                        .key(format!("report-{id}")),
                );
            }
            form = form
                .child(transport)
                .child(field(host, p, 0, "report-url", "Destination URL"));
            if st.transport == "reddb" {
                form = form.child(field(host, p, 1, "report-queue", "Queue name"));
            }
            form = form.child(field(
                host,
                p,
                2,
                "report-secret",
                if st.transport == "reddb" {
                    "Access token"
                } else {
                    "Signing secret"
                },
            ));
            if snap.configured {
                form = form.child(text(contract::SAVED).font(BODY).color(p.muted));
            }
            form = form.child(action::<H>(p, "report-save", "Save", |s| save(s)));
            content = content.child(catalog(p, "report-form", vec![form]));
            if snap.enabled {
                content = content.child(action::<H>(
                    p,
                    "report-flush",
                    "Send pending reports",
                    |s| start(s, Action::Flush),
                ));
            }
        }
        let mut rows = Vec::new();
        for (i, d) in snap.deliveries.iter().enumerate() {
            let mut line = col()
                .w_full()
                .py(scale::INSET)
                .gap(scale::GAP)
                .child(text(d.id.clone()).font(NAME).color(p.text).truncate())
                .child(text(d.detail.clone()).font(BODY).color(p.muted));
            if d.retryable() && !st.busy && host.can_write() {
                for (current, title) in [(false, "Retry original"), (true, "Retry current")] {
                    if current && !snap.enabled {
                        continue;
                    }
                    let id = d.id.clone();
                    line = line.child(action::<H>(
                        p,
                        &format!("report-retry-{current}-{i}"),
                        title,
                        move |s| start(s, Action::Retry(id.clone(), current)),
                    ));
                }
            }
            rows.push(line);
        }
        if !rows.is_empty() {
            content = content.child(catalog(p, "report-deliveries", rows));
        }
    }
    page(p, "settings-reporting-page", head, content)
}
