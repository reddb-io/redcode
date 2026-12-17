//! Extensions → Tools. All reads and writes use the server selected in Settings.
use super::{BODY, ExtensionsTab, NAME, Page};
use crate::{
    host::SettingsHost,
    jobs::{SettingsJob, SettingsRequest},
};
use opencode_kit::{client::Server, servers::ServerKey};
use opencode_ui::{
    palette::{Pal, kit},
    widgets::button,
};
use rune::{El, Tx, col, row, text};
use rune_kit::ButtonVariant;
use serde_json::Value;
#[path = "host_tools.rs"]
pub mod contract;
use contract::{Operation, Tools};

#[derive(Default)]
pub struct State {
    server: Option<ServerKey>,
    tools: Tools,
}
impl State {
    pub fn clear(&mut self) {
        self.tools.clear();
        self.server = None;
    }
}
pub fn execute(server: &Server, op: Operation) -> Option<Value> {
    match op {
        Operation::Load => (),
        Operation::Configure(v) => {
            server
                .call("POST", "/api/agent-tools/config", Some(v))
                .ok()?;
        }
        Operation::Probe(id) => {
            server
                .call("POST", &format!("/api/agent-tools/{id}/probe"), None)
                .ok()?;
        }
        Operation::Install(id) => {
            server
                .call("POST", &format!("/api/agent-tools/{id}/install"), None)
                .ok()?;
        }
    }
    server.call("GET", "/api/agent-tools", None).ok()
}
pub fn load(s: &mut dyn SettingsHost) {
    let active = &s.settings_pages().server.key;
    if s.settings_pages().tools.server.as_ref() != Some(active) {
        s.settings_pages_mut().tools.clear();
    }
    request(s, Operation::Load)
}
fn request(s: &mut dyn SettingsHost, op: Operation) {
    let server = s.settings_pages().server.key.clone();
    if !matches!(op, Operation::Load)
        && (!s.can_write() || s.settings_pages().tools.server.as_ref() != Some(&server))
    {
        return;
    }
    let state = &mut s.settings_pages_mut().tools;
    let Some(seq) = state.tools.start() else {
        return;
    };
    state.server = Some(server.clone());
    s.spawn_job(SettingsJob::ForServer {
        server: server.clone(),
        request: SettingsRequest::Tools { server, seq, op },
    });
}
pub fn apply(s: &mut dyn SettingsHost, server: ServerKey, seq: u64, result: Option<Value>) {
    let pages = s.settings_pages_mut();
    if pages.page == Page::Extensions
        && pages.tab == ExtensionsTab::Tools
        && pages.server.key == server
        && pages.tools.server.as_ref() == Some(&server)
    {
        pages.tools.tools.finish(seq, result);
    }
}
fn command<H: SettingsHost + 'static>(p: &Pal, id: String, label: &str, op: Operation) -> El {
    button(label.to_owned(), ButtonVariant::Neutral)
        .on_press(move |s: &mut H, tx: &mut Tx| {
            request(s, op.clone());
            tx.instant();
        })
        .build(&kit(p))
        .key(id)
}
pub fn view<H: SettingsHost + 'static>(s: &H, p: &Pal) -> Vec<El> {
    let st = &s.settings_pages().tools;
    let mut list = Vec::new();
    if st.tools.busy {
        list.push(text("Loading tool status…").font(BODY).color(p.muted));
        return list;
    }
    list.push(command::<H>(
        p,
        "host-tools-refresh".into(),
        "Refresh",
        Operation::Load,
    ));
    if !st.tools.note.is_empty() {
        list.push(text(st.tools.note).font(BODY).color(p.text));
    }
    if st.server.as_ref() != Some(&s.settings_pages().server.key) {
        return list;
    }
    list.push(
        text(format!("Host · {}", st.tools.host))
            .font(NAME)
            .color(p.text),
    );
    for tool in &st.tools.items {
        let mut card = col()
            .w_full()
            .gap(super::scale::GAP)
            .child(text(tool.title).font(NAME).color(p.text))
            .child(text(tool.status()).font(BODY).color(p.muted));
        if s.can_write() {
            let mut actions = row().w_full().flex_wrap().gap(super::scale::GAP);
            for (key, label, op) in tool.actions() {
                actions = actions.child(command::<H>(
                    p,
                    format!("host-{}-{key}", tool.id),
                    label,
                    op,
                ));
            }
            card = card.child(actions);
        }
        list.push(card);
    }
    list
}
