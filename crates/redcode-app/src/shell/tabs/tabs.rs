//! 1:1 port of `packages/app/src/shell/tabs/tabs.tsx`
//! (including per-tab scoped state memory from `packages/app/src/shell/tabs/memory.ts`).

use crate::composer::prompt_parts::{append_prompt, prompt_length};
use crate::composer::schema::{ComposerStore, ContentPart, PromptModel, TextPart};
use crate::runtime::persistence::uuid::uuid;
use crate::schema::{session, session_message};
use crate::shell::routes::session::session_href;
use crate::shell::state::layout::LayoutRoute;
use crate::shell::tabs::closed::{
    ClosedTab, list_closed_tabs, next_tab_after_close, push_closed_tab, remove_closed_tabs,
    take_closed_tab,
};
pub use crate::shell::tabs::schema::{
    Draft as DraftTab, DraftMcp, Info as TabInfo, RegionState, ServerKey, Session as SessionTab,
    Tab,
};
use crate::shell::titlebar::session_events::SessionTabsRemovedDetail;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSelectionModel {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSelection {
    pub agent: String,
    pub model: ComposerSelectionModel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PendingSession {
    pub draft: DraftTab,
    pub message: session_message::User,
    pub selection: ComposerSelection,
    pub composer: ComposerStore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabRegion {
    Dock,
    Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TabRegionSize {
    DockHeight,
    SessionWidth,
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if unreserved {
            out.push(byte as char);
        } else {
            use fmt::Write as _;
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub fn draft_href(draft_id: &str) -> String {
    format!("/new-session?draftId={}", encode_uri_component(draft_id))
}

pub fn tab_href(tab: &Tab) -> String {
    match tab {
        Tab::Draft(draft) => draft_href(&draft.draft_id),
        Tab::Session(session) => session_href(
            &session.server,
            session
                .route_session_id
                .as_deref()
                .unwrap_or(&session.session_id),
        ),
    }
}

pub fn tab_key(tab: &Tab) -> String {
    match tab {
        Tab::Draft(draft) => format!("draft:{}", draft.draft_id),
        Tab::Session(session) => format!(
            "{}\n{}",
            session.server,
            session_href(&session.server, &session.session_id)
        ),
    }
}

pub fn find_session_tab<'a>(
    tabs: &'a [Tab],
    server: &ServerKey,
    session_id: &str,
) -> Option<&'a Tab> {
    tabs.iter().find(|tab| match tab {
        Tab::Session(s) => {
            &s.server == server
                && (s.session_id == session_id
                    || s.route_session_id.as_deref() == Some(session_id))
        }
        Tab::Draft(_) => false,
    })
}

pub fn session_id_has_open_tab(tabs: &[Tab], server: &ServerKey, session_id: &str) -> bool {
    find_session_tab(tabs, server, session_id).is_some()
}

pub fn session_has_open_tab(tabs: &[Tab], server: &ServerKey, session: &session::Info) -> bool {
    session_id_has_open_tab(tabs, server, session.id.as_str())
}

// --- TabMemory (1:1 port of packages/app/src/shell/tabs/memory.ts) ---

pub type CleanupFn = Box<dyn FnOnce() + Send + Sync>;

#[derive(Default)]
pub struct TabMemoryCleanup {
    cleanups: Vec<CleanupFn>,
}

impl TabMemoryCleanup {
    pub fn on_cleanup(&mut self, f: impl FnOnce() + Send + Sync + 'static) {
        self.cleanups.push(Box::new(f));
    }

    fn run(self) {
        for cleanup in self.cleanups {
            cleanup();
        }
    }
}

struct MemoryEntry {
    value: Box<dyn Any + Send + Sync>,
    cleanup: TabMemoryCleanup,
}

#[derive(Default)]
pub struct TabMemory {
    entries: HashMap<String, HashMap<String, MemoryEntry>>,
}

impl TabMemory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get<T: Any + Send + Sync + 'static>(&self, key: &str, name: &str) -> Option<&T> {
        self.entries
            .get(key)?
            .get(name)?
            .value
            .downcast_ref::<T>()
    }

    pub fn get_mut<T: Any + Send + Sync + 'static>(
        &mut self,
        key: &str,
        name: &str,
    ) -> Option<&mut T> {
        self.entries
            .get_mut(key)?
            .get_mut(name)?
            .value
            .downcast_mut::<T>()
    }

    pub fn ensure<T, F>(&mut self, key: &str, name: &str, init: F) -> &T
    where
        T: Any + Send + Sync + 'static,
        F: FnOnce(&mut TabMemoryCleanup) -> T,
    {
        let bucket = self.entries.entry(key.to_owned()).or_default();
        if !bucket.contains_key(name) {
            let mut cleanup = TabMemoryCleanup::default();
            let value = init(&mut cleanup);
            bucket.insert(
                name.to_owned(),
                MemoryEntry {
                    value: Box::new(value),
                    cleanup,
                },
            );
        }
        bucket
            .get(name)
            .and_then(|entry| entry.value.downcast_ref::<T>())
            .expect("tab memory entry type matches")
    }

    pub fn remove(&mut self, key: &str) {
        let Some(state) = self.entries.remove(key) else {
            return;
        };
        for entry in state.into_values() {
            entry.cleanup.run();
        }
    }

    pub fn dispose(&mut self) {
        let keys: Vec<String> = self.entries.keys().cloned().collect();
        for key in keys {
            self.remove(&key);
        }
    }
}

pub fn create_tab_memory() -> TabMemory {
    TabMemory::new()
}

// --- TabsController (1:1 headless port of TabsProvider / useTabs) ---

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewDraftInput {
    pub server: ServerKey,
    pub directory: String,
    pub worktree: Option<String>,
    pub branch: Option<String>,
    pub mcp: Option<DraftMcp>,
    pub prompt: Option<String>,
    pub model: Option<PromptModel>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftTabUpdate {
    pub directory: Option<String>,
    pub worktree: Option<Option<String>>,
    pub branch: Option<Option<String>>,
    pub mcp: Option<Option<DraftMcp>>,
}

#[derive(Default)]
pub struct TabsController {
    store: Vec<Tab>,
    recent: Option<String>,
    info: BTreeMap<String, TabInfo>,
    regions: BTreeMap<String, RegionState>,
    closed: Vec<ClosedTab>,
    pending: BTreeMap<String, PendingSession>,
    memory: TabMemory,
    last_navigated: Option<String>,
}

impl TabsController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn store(&self) -> &[Tab] {
        &self.store
    }

    pub fn info(&self) -> &BTreeMap<String, TabInfo> {
        &self.info
    }

    pub fn closed(&self) -> &[ClosedTab] {
        &self.closed
    }

    pub fn closed_list(&self) -> Vec<ClosedTab> {
        list_closed_tabs(&self.closed, &self.store)
    }

    pub fn recent_key(&self) -> Option<&str> {
        self.recent.as_deref()
    }

    pub fn last_navigated(&self) -> Option<&str> {
        self.last_navigated.as_deref()
    }

    fn remove_info(&mut self, key: &str) {
        self.info.remove(key);
    }

    fn remove_regions(&mut self, key: &str) {
        self.regions.remove(key);
    }

    fn navigate(&mut self, href: String) -> String {
        self.last_navigated = Some(href.clone());
        href
    }

    fn navigate_tab(&mut self, tab: &Tab) -> String {
        let href = tab_href(tab);
        self.recent = Some(tab_key(tab));
        self.navigate(href)
    }

    /// Drops tabs, closed records, and auxiliary entries belonging to servers no longer in `known_servers`.
    pub fn prune_unknown_servers(&mut self, known_servers: &HashSet<String>) {
        let mut next = Vec::with_capacity(self.store.len());
        let mut removed_keys = Vec::new();
        for tab in self.store.drain(..) {
            let server_str = match &tab {
                Tab::Session(s) => s.server.as_str(),
                Tab::Draft(d) => d.server.as_str(),
            };
            if known_servers.contains(server_str) {
                next.push(tab);
            } else {
                removed_keys.push(tab_key(&tab));
            }
        }
        self.store = next;

        for key in &removed_keys {
            self.memory.remove(key);
            self.remove_info(key);
            self.remove_regions(key);
        }

        if let Some(ref recent) = self.recent
            && !self.store.iter().any(|tab| tab_key(tab) == *recent)
        {
            self.recent = None;
        }

        let live_keys: HashSet<String> = self.store.iter().map(tab_key).collect();
        self.info.retain(|key, _| live_keys.contains(key));
        self.regions.retain(|key, _| live_keys.contains(key));
        self.closed
            .retain(|entry| known_servers.contains(entry.tab.server.as_str()));
    }

    pub fn add_session_tab(&mut self, tab: SessionTab) -> Tab {
        let next = Tab::Session(tab);
        let key = tab_key(&next);
        if let Some(existing) = self.store.iter().find(|item| tab_key(item) == key) {
            return existing.clone();
        }
        self.store.push(next.clone());
        next
    }

    pub fn reorder(&mut self, keys: &[String]) {
        let by_key: HashMap<String, Tab> = self
            .store
            .iter()
            .map(|tab| (tab_key(tab), tab.clone()))
            .collect();
        let next: Vec<Tab> = keys
            .iter()
            .filter_map(|key| by_key.get(key).cloned())
            .collect();
        if next.len() != self.store.len() {
            return;
        }
        self.store = next;
    }

    pub fn draft(&self, draft_id: &str) -> Result<&DraftTab> {
        self.store
            .iter()
            .find_map(|item| match item {
                Tab::Draft(draft) if draft.draft_id == draft_id => Some(draft),
                _ => None,
            })
            .ok_or_else(|| anyhow::anyhow!("Draft not found: {draft_id}"))
    }

    pub fn new_draft(&mut self, input: NewDraftInput) -> DraftTab {
        let draft_id = uuid();
        let tab = DraftTab {
            draft_id: draft_id.clone(),
            server: input.server,
            directory: input.directory,
            worktree: input.worktree,
            branch: input.branch,
            mcp: input.mcp,
        };
        let wrapped = Tab::Draft(tab.clone());
        let mut initial_composer = ComposerStore::default();
        if let Some(prompt_text) = input.prompt {
            let end = prompt_text.encode_utf16().count() as f64;
            initial_composer.prompt = vec![ContentPart::Text(TextPart {
                content: prompt_text,
                start: 0.0,
                end,
            })];
        }
        initial_composer.model = input.model;
        self.memory
            .ensure(&tab_key(&wrapped), "prompt", |_| initial_composer);
        self.store.push(wrapped);
        self.navigate(draft_href(&draft_id));
        tab
    }

    pub fn update_draft(&mut self, draft_id: &str, update: DraftTabUpdate) {
        for tab in &mut self.store {
            if let Tab::Draft(draft) = tab
                && draft.draft_id == draft_id
            {
                if let Some(dir) = update.directory {
                    draft.directory = dir;
                }
                if let Some(wt) = update.worktree {
                    draft.worktree = wt;
                }
                if let Some(branch) = update.branch {
                    draft.branch = branch;
                }
                if let Some(mcp) = update.mcp {
                    draft.mcp = mcp;
                }
                break;
            }
        }
    }

    pub fn initialize_draft_worktrees(
        &mut self,
        server: &ServerKey,
        directory: &str,
        worktree: &str,
    ) {
        for tab in &mut self.store {
            if let Tab::Draft(draft) = tab
                && &draft.server == server
                && draft.directory == directory
                && draft.worktree.is_none()
            {
                draft.worktree = Some(worktree.to_owned());
            }
        }
    }

    pub fn promote_draft(
        &mut self,
        draft_id: &str,
        session: SessionTab,
        current_pathname: &str,
        current_draft_id: Option<&str>,
    ) {
        let active = current_pathname == "/new-session" && current_draft_id == Some(draft_id);
        let next = Tab::Session(session);
        if let Some(index) = self
            .store
            .iter()
            .position(|tab| matches!(tab, Tab::Draft(d) if d.draft_id == draft_id))
        {
            self.store[index] = next.clone();
        }
        let draft_key = format!("draft:{draft_id}");
        if self.recent.as_deref() == Some(draft_key.as_str()) {
            self.recent = Some(tab_key(&next));
        }
        if active {
            self.navigate_tab(&next);
        }
        self.memory.remove(&draft_key);
    }

    pub fn pending_session(
        &self,
        server: &ServerKey,
        session_id: &str,
    ) -> Option<&PendingSession> {
        let key = tab_key(&Tab::Session(SessionTab {
            server: server.clone(),
            session_id: session_id.to_owned(),
            route_session_id: None,
            route_parent_id: None,
        }));
        self.pending.get(&key)
    }

    pub fn prepare_session(
        &mut self,
        draft_id: &str,
        session: SessionTab,
        message: session_message::User,
        selection: ComposerSelection,
        current_pathname: &str,
        current_draft_id: Option<&str>,
    ) -> Result<String> {
        let draft = self.draft(draft_id)?.clone();
        let next = Tab::Session(session);
        let key = tab_key(&next);
        let composer = ComposerStore::default();
        self.pending.insert(
            key.clone(),
            PendingSession {
                draft: draft.clone(),
                message,
                selection,
                composer,
            },
        );

        if let Some(index) = self
            .store
            .iter()
            .position(|tab| matches!(tab, Tab::Draft(d) if d.draft_id == draft_id))
        {
            let active =
                current_pathname == "/new-session" && current_draft_id == Some(draft_id);
            self.store[index] = next.clone();
            if self.recent.as_deref() == Some(tab_key(&Tab::Draft(draft)).as_str()) {
                self.recent = Some(key.clone());
            }
            if active {
                self.navigate_tab(&next);
            }
        }

        Ok(key)
    }

    pub fn complete_pending_session(
        &mut self,
        session_tab_key: &str,
        target: Option<&mut ComposerStore>,
    ) {
        let Some(pending) = self.pending.remove(session_tab_key) else {
            return;
        };
        if prompt_length(&pending.composer.prompt) > 0
            && let Some(dst) = target
        {
            dst.prompt = pending.composer.prompt;
            dst.cursor = pending.composer.cursor;
        }
        self.memory.remove(&tab_key(&Tab::Draft(pending.draft)));
    }

    pub fn rollback_pending_session(
        &mut self,
        session_tab_key: &str,
        worktree: Option<String>,
        current_route: &LayoutRoute,
    ) {
        let Some(pending) = self.pending.remove(session_tab_key) else {
            return;
        };
        let draft_key = tab_key(&Tab::Draft(pending.draft.clone()));
        if prompt_length(&pending.composer.prompt) > 0
            && let Some(original) = self.memory.get_mut::<ComposerStore>(&draft_key, "prompt")
        {
            let restored = append_prompt(&original.prompt, &pending.composer.prompt);
            let len = prompt_length(&restored) as f64;
            original.prompt = restored;
            original.cursor = Some(len);
        }

        let mut restored_session_server: Option<(ServerKey, String)> = None;
        if let Some(index) = self
            .store
            .iter()
            .position(|tab| tab_key(tab) == session_tab_key)
        {
            if let Tab::Session(ref s) = self.store[index] {
                restored_session_server = Some((s.server.clone(), s.session_id.clone()));
            }
            let restored_draft = match worktree {
                None => pending.draft.clone(),
                Some(wt) => DraftTab {
                    worktree: Some(wt),
                    branch: None,
                    ..pending.draft.clone()
                },
            };
            let restored_tab = Tab::Draft(restored_draft);
            self.store[index] = restored_tab.clone();
            if self.recent.as_deref() == Some(session_tab_key) {
                self.recent = Some(tab_key(&restored_tab));
            }
            if let (
                Some((sess_server, sess_id)),
                LayoutRoute::Session { server, session_id },
            ) = (&restored_session_server, current_route)
                && server == sess_server
                && session_id == sess_id
            {
                self.navigate_tab(&restored_tab);
            }
        }

        if let Some((ref server, ref session_id)) = restored_session_server {
            self.closed = remove_closed_tabs(&self.closed, server, &[session_id.as_str()]);
        }
        self.memory.remove(session_tab_key);
        self.remove_info(session_tab_key);

        let draft_still_present = self
            .store
            .iter()
            .any(|tab| matches!(tab, Tab::Draft(d) if d.draft_id == pending.draft.draft_id));
        if !draft_still_present {
            self.memory.remove(&draft_key);
        }
    }

    pub fn remove_tab(&mut self, index: usize, current_pathname: &str) -> Option<String> {
        let tab = self.store.get(index)?.clone();
        let key = tab_key(&tab);
        let active = self.recent.as_deref() == Some(key.as_str()) && current_pathname != "/";
        let next_tab = next_tab_after_close(&self.store, index, active).map(|opt| opt.cloned());

        self.store.remove(index);
        let navigated = match next_tab {
            Some(None) => {
                self.recent = None;
                Some(self.navigate("/".to_owned()))
            }
            Some(Some(target)) => Some(self.navigate_tab(&target)),
            None => None,
        };

        self.memory.remove(&key);
        self.remove_info(&key);
        self.remove_regions(&key);
        navigated
    }

    /// User-initiated close: records session tabs so they can be reopened.
    pub fn close_tab(&mut self, index: usize, current_pathname: &str) -> Option<String> {
        let tab = self.store.get(index)?.clone();
        if matches!(tab, Tab::Session(_)) {
            let info = self.info.get(&tab_key(&tab)).cloned();
            self.closed = push_closed_tab(&self.closed, &tab, index, info);
        }
        self.remove_tab(index, current_pathname)
    }

    pub fn reopen_closed_tab(
        &mut self,
        target: Option<&SessionTab>,
        append: bool,
    ) -> Option<Tab> {
        let result = take_closed_tab(&self.closed, &self.store, target);
        if result.stack.len() == self.closed.len() {
            return None;
        }
        self.closed = result.stack;
        let entry = result.entry?;
        let index = if append {
            self.store.len()
        } else {
            entry.index.min(self.store.len())
        };
        let tab = Tab::Session(entry.tab);
        let key = tab_key(&tab);
        if let Some(info) = entry.info {
            self.info.insert(key.clone(), info);
        }
        if !self.store.iter().any(|item| tab_key(item) == key) {
            self.store.insert(index, tab.clone());
        }
        self.navigate_tab(&tab);
        Some(tab)
    }

    pub fn remove_session_tab(
        &mut self,
        server: &ServerKey,
        session_id: &str,
        current_pathname: &str,
    ) {
        self.closed = remove_closed_tabs(&self.closed, server, &[session_id]);
        let index = self.store.iter().position(|tab| match tab {
            Tab::Session(s) => {
                &s.server == server
                    && (s.session_id == session_id
                        || s.route_session_id.as_deref() == Some(session_id))
            }
            Tab::Draft(_) => false,
        });
        if let Some(idx) = index {
            self.remove_tab(idx, current_pathname);
        }
    }

    /// Removes all tabs and closed entries for `server`, returning removed draft IDs for persistence cleanup.
    pub fn remove_server(&mut self, key: &ServerKey) -> Vec<String> {
        self.closed.retain(|entry| &entry.tab.server != key);
        let mut drafts = Vec::new();
        let mut removed = Vec::new();
        self.store.retain(|tab| {
            let matches_server = match tab {
                Tab::Session(s) => &s.server == key,
                Tab::Draft(d) => {
                    if &d.server == key {
                        drafts.push(d.draft_id.clone());
                        true
                    } else {
                        false
                    }
                }
            };
            if matches_server {
                removed.push(tab_key(tab));
                false
            } else {
                true
            }
        });
        for tab_k in &removed {
            self.memory.remove(tab_k);
            self.remove_info(tab_k);
        }
        if let Some(ref recent) = self.recent
            && removed.contains(recent)
        {
            self.recent = None;
        }
        drafts
    }

    pub fn remove_sessions(
        &mut self,
        input: &SessionTabsRemovedDetail,
        current_route: &LayoutRoute,
    ) -> Option<String> {
        let id_refs: Vec<&str> = input.session_ids.iter().map(String::as_str).collect();
        self.closed = remove_closed_tabs(&self.closed, &input.server, &id_refs);

        let session_ids: HashSet<&str> = id_refs.into_iter().collect();
        let removed: Vec<String> = self
            .store
            .iter()
            .filter(|tab| match tab {
                Tab::Session(s) => {
                    s.server == input.server && session_ids.contains(s.session_id.as_str())
                }
                Tab::Draft(_) => false,
            })
            .map(tab_key)
            .collect();

        let current_index = match current_route {
            LayoutRoute::Session { server, session_id } => {
                self.store.iter().position(|tab| match tab {
                    Tab::Session(s) => &s.server == server && &s.session_id == session_id,
                    Tab::Draft(_) => false,
                })
            }
            _ => None,
        };

        let removed_current = current_index
            .and_then(|idx| self.store.get(idx))
            .is_some_and(|tab| match tab {
                Tab::Session(s) => {
                    s.server == input.server && session_ids.contains(s.session_id.as_str())
                }
                Tab::Draft(_) => false,
            });

        self.store.retain(|tab| match tab {
            Tab::Session(s) => {
                !(s.server == input.server && session_ids.contains(s.session_id.as_str()))
            }
            Tab::Draft(_) => true,
        });

        let navigated = if removed_current {
            let idx = current_index.unwrap_or(0).min(self.store.len());
            let next_tab = self.store[idx..]
                .iter()
                .find(|tab| matches!(tab, Tab::Session(_)))
                .or_else(|| {
                    self.store[..idx]
                        .iter()
                        .rev()
                        .find(|tab| matches!(tab, Tab::Session(_)))
                })
                .cloned();
            match next_tab {
                Some(target) => Some(self.navigate_tab(&target)),
                None => Some(self.navigate("/".to_owned())),
            }
        } else {
            None
        };

        if let Some(ref recent) = self.recent
            && removed.contains(recent)
        {
            self.recent = None;
        }
        for key in &removed {
            self.memory.remove(key);
            self.remove_info(key);
        }

        navigated
    }

    pub fn remember_session_info(
        &mut self,
        tab: &SessionTab,
        session: &session::Info,
        prompted: bool,
    ) {
        let key = tab_key(&Tab::Session(tab.clone()));
        let current = self.info.get(&key);
        let next = TabInfo {
            title: session.title.clone(),
            directory: Some(session.location.directory.as_str().to_owned()),
            prompted: Some(current.and_then(|c| c.prompted).unwrap_or(false) || prompted),
        };
        if current == Some(&next) {
            return;
        }
        self.info.insert(key, next);
    }

    pub fn select(&mut self, tab: &Tab) -> String {
        self.navigate_tab(tab)
    }

    pub fn remember(&mut self, tab: &Tab) {
        let key = tab_key(tab);
        if self.recent.as_deref() != Some(key.as_str()) {
            self.recent = Some(key);
        }
    }

    pub fn remember_session_route(
        &mut self,
        tab: &SessionTab,
        session_id: &str,
        parent_id: Option<&str>,
    ) {
        let key = tab_key(&Tab::Session(tab.clone()));
        let Some(item) = self.store.iter_mut().find(|item| tab_key(item) == key) else {
            return;
        };
        if let Tab::Session(s) = item {
            if session_id == s.session_id {
                s.route_session_id = None;
                s.route_parent_id = None;
            } else {
                s.route_session_id = Some(session_id.to_owned());
                s.route_parent_id = parent_id.map(str::to_owned);
            }
        }
    }

    pub fn toggle_home(&mut self, home: bool, current: Option<&Tab>) -> Option<String> {
        if home {
            let recent = self.recent.as_deref()?;
            let tab = self
                .store
                .iter()
                .find(|tab| tab_key(tab) == recent)
                .cloned()?;
            return Some(self.navigate_tab(&tab));
        }
        if let Some(curr) = current {
            self.recent = Some(tab_key(curr));
        }
        Some(self.navigate("/".to_owned()))
    }

    pub fn state<T, F>(&mut self, tab: &Tab, name: &str, init: F) -> &T
    where
        T: Any + Send + Sync + 'static,
        F: FnOnce(&mut TabMemoryCleanup) -> T,
    {
        self.memory.ensure(&tab_key(tab), name, init)
    }

    pub fn state_value<T: Any + Send + Sync + 'static>(&self, tab: &Tab, name: &str) -> Option<&T> {
        self.memory.get::<T>(&tab_key(tab), name)
    }

    pub fn region(&self, tab: Option<&Tab>, region: TabRegion) -> bool {
        let Some(tab) = tab else {
            return false;
        };
        let Some(state) = self.regions.get(&tab_key(tab)) else {
            return false;
        };
        match region {
            TabRegion::Dock => state.dock.unwrap_or(false),
            TabRegion::Side => state.side.unwrap_or(false),
        }
    }

    pub fn set_region(&mut self, tab: Option<&Tab>, region: TabRegion, opened: bool) {
        let Some(tab) = tab else {
            return;
        };
        let key = tab_key(tab);
        let entry = self.regions.entry(key).or_default();
        match region {
            TabRegion::Dock => {
                if entry.dock != Some(opened) {
                    entry.dock = Some(opened);
                }
            }
            TabRegion::Side => {
                if entry.side != Some(opened) {
                    entry.side = Some(opened);
                }
            }
        }
    }

    pub fn region_size(&self, tab: Option<&Tab>, size: TabRegionSize) -> Option<f64> {
        let state = self.regions.get(&tab_key(tab?))?;
        match size {
            TabRegionSize::DockHeight => state.dock_height,
            TabRegionSize::SessionWidth => state.session_width,
        }
    }

    pub fn set_region_size(&mut self, tab: Option<&Tab>, size: TabRegionSize, value: f64) {
        let Some(tab) = tab else {
            return;
        };
        let key = tab_key(tab);
        let entry = self.regions.entry(key).or_default();
        match size {
            TabRegionSize::DockHeight => {
                if entry.dock_height != Some(value) {
                    entry.dock_height = Some(value);
                }
            }
            TabRegionSize::SessionWidth => {
                if entry.session_width != Some(value) {
                    entry.session_width = Some(value);
                }
            }
        }
    }

    pub fn dispose(&mut self) {
        self.memory.dispose();
    }
}

/// Validates a non-empty draft ID helper for external callers.
pub fn require_draft_id(draft_id: Option<&str>) -> Result<String> {
    match draft_id.filter(|s| !s.is_empty()) {
        Some(id) => Ok(id.to_owned()),
        None => bail!("Draft ID is required"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tabs::schema::{
        Recent, decode_closed, decode_regions, decode_tabs, encode_regions,
    };
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn server() -> ServerKey {
        ServerKey::make("local\nhttp://localhost:4096")
    }

    fn session_tab(session_id: &str) -> SessionTab {
        SessionTab {
            server: server(),
            session_id: session_id.to_owned(),
            route_session_id: None,
            route_parent_id: None,
        }
    }

    fn wrapped_session(session_id: &str) -> Tab {
        Tab::Session(session_tab(session_id))
    }

    #[test]
    fn round_trips_draft_mcp_choices_without_changing_older_drafts() {
        let legacy = Tab::Draft(DraftTab {
            draft_id: "legacy-draft".to_owned(),
            server: server(),
            directory: "/project".to_owned(),
            worktree: None,
            branch: None,
            mcp: None,
        });
        let draft = Tab::Draft(DraftTab {
            draft_id: "mcp-draft".to_owned(),
            server: server(),
            directory: "/project".to_owned(),
            worktree: Some("create".to_owned()),
            branch: None,
            mcp: Some(DraftMcp {
                target: "new-worktree".to_owned(),
                states: BTreeMap::from([("first".to_owned(), true), ("second".to_owned(), false)]),
            }),
        });

        let encoded = serde_json::to_value(vec![legacy.clone(), draft.clone()]).unwrap();
        let restored = decode_tabs(&encoded);
        assert_eq!(restored, vec![legacy.clone(), draft.clone()]);
        assert_eq!(
            decode_tabs(&serde_json::to_value(&restored).unwrap()),
            vec![legacy, draft]
        );
    }

    #[test]
    fn drops_malformed_tabs_and_invalid_top_level_data() {
        let s = server();
        let cases: &[(&str, serde_json::Value, Vec<Tab>)] = &[
            (
                "null and malformed tabs",
                json!([
                    null,
                    { "type": "session", "server": s, "sessionId": "a" },
                    { "type": "session", "server": s },
                    { "type": "unknown", "server": s },
                    "invalid"
                ]),
                vec![wrapped_session("a")],
            ),
            (
                "tabs without a server",
                json!([{ "type": "session", "sessionId": "a" }]),
                vec![],
            ),
            ("null top-level data", json!(null), vec![]),
            ("object top-level data", json!({}), vec![]),
        ];

        for (name, stored, expected) in cases {
            assert_eq!(decode_tabs(stored), *expected, "case={name}");
        }
    }

    #[test]
    fn preserves_the_active_child_route_and_drops_an_invalid_one() {
        let s = server();
        assert_eq!(
            decode_tabs(&json!([{
                "type": "session",
                "server": s,
                "sessionId": "root",
                "routeSessionId": "child",
                "routeParentId": "parent"
            }])),
            vec![Tab::Session(SessionTab {
                server: s.clone(),
                session_id: "root".to_owned(),
                route_session_id: Some("child".to_owned()),
                route_parent_id: Some("parent".to_owned()),
            })]
        );
        assert_eq!(
            decode_tabs(&json!([{
                "type": "session",
                "server": s,
                "sessionId": "parent",
                "routeSessionId": 1
            }])),
            vec![wrapped_session("parent")]
        );
        assert_eq!(
            decode_tabs(&json!([{
                "type": "session",
                "server": s,
                "sessionId": "parent",
                "routeSessionId": "child",
                "routeParentId": 1
            }])),
            vec![Tab::Session(SessionTab {
                server: s,
                session_id: "parent".to_owned(),
                route_session_id: Some("child".to_owned()),
                route_parent_id: None,
            })]
        );
    }

    #[test]
    fn encodes_only_canonical_tabs_and_preserves_drafts() {
        let s = server();
        let draft = Tab::Draft(DraftTab {
            draft_id: "draft".to_owned(),
            server: s.clone(),
            directory: "/project".to_owned(),
            worktree: None,
            branch: Some("main".to_owned()),
            mcp: None,
        });
        let tabs = decode_tabs(&json!([
            {
                "type": "session",
                "server": s,
                "sessionId": "root",
                "routeSessionId": "root",
                "routeParentId": "stale",
                "legacy": true
            },
            draft
        ]));

        assert_eq!(tabs, vec![wrapped_session("root"), draft]);
        let encoded = serde_json::to_value(&tabs).unwrap();
        assert_eq!(decode_tabs(&encoded), tabs);
    }

    #[test]
    fn salvages_valid_closed_session_tabs() {
        let s = server();
        assert_eq!(
            decode_closed(&json!([
                { "tab": { "type": "session", "server": s, "sessionId": "a" }, "index": 1 },
                { "tab": { "type": "session", "server": s, "sessionId": "b" }, "index": -1 },
                { "tab": { "type": "draft", "server": s, "draftID": "d", "directory": "/project" }, "index": 0 },
                null
            ])),
            vec![ClosedTab {
                tab: session_tab("a"),
                index: 1,
                info: None,
            }]
        );
    }

    #[test]
    fn validates_auxiliary_tab_state() {
        assert_eq!(
            Recent::decode_with_initial(&json!({ "key": 1 }), Recent { key: None }),
            Recent { key: None }
        );
        let empty_infos: BTreeMap<String, TabInfo> = serde_json::from_value(json!({})).unwrap();
        assert!(empty_infos.is_empty());
        assert_eq!(decode_regions(&json!({})).unwrap(), BTreeMap::new());
        let infos: BTreeMap<String, TabInfo> =
            serde_json::from_value(json!({ "tab": { "title": "Title", "directory": "/project" } }))
                .unwrap();
        assert_eq!(
            infos,
            BTreeMap::from([(
                "tab".to_owned(),
                TabInfo {
                    title: Some("Title".to_owned()),
                    directory: Some("/project".to_owned()),
                    prompted: None,
                }
            )])
        );
        let regions =
            decode_regions(&json!({ "tab": { "terminal": true, "terminalHeight": 300 } })).unwrap();
        assert_eq!(
            regions,
            BTreeMap::from([(
                "tab".to_owned(),
                RegionState {
                    dock: Some(true),
                    side: None,
                    dock_height: Some(300.0),
                    session_width: None,
                }
            )])
        );
        assert_eq!(
            encode_regions(&regions),
            json!({ "tab": { "terminal": true, "terminalHeight": 300.0 } })
        );
        assert!(decode_regions(&json!({ "tab": { "terminal": "yes" } })).is_err());
    }

    #[test]
    fn session_tab_identity_stays_rooted_while_its_href_follows_the_child_route() {
        let parent = wrapped_session("parent");
        let child = Tab::Session(SessionTab {
            route_session_id: Some("child".to_owned()),
            ..session_tab("parent")
        });

        assert_eq!(tab_key(&child), tab_key(&parent));
        assert!(tab_href(&child).contains("/session/child"));
    }

    #[test]
    fn finds_open_root_and_routed_session_tabs() {
        let tab = Tab::Session(SessionTab {
            route_session_id: Some("child".to_owned()),
            ..session_tab("root")
        });
        let tabs = [tab.clone()];

        assert_eq!(find_session_tab(&tabs, &server(), "root"), Some(&tab));
        assert_eq!(find_session_tab(&tabs, &server(), "child"), Some(&tab));
        assert_eq!(find_session_tab(&tabs, &server(), "closed"), None);
        assert!(session_id_has_open_tab(&tabs, &server(), "root"));
        assert!(session_id_has_open_tab(&tabs, &server(), "child"));
        assert!(!session_id_has_open_tab(&tabs, &server(), "closed"));
        assert!(!session_id_has_open_tab(
            &tabs,
            &ServerKey::make("other"),
            "root"
        ));
    }

    #[test]
    fn tab_memory_keeps_state_until_its_tab_is_removed() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        struct Boxed {
            value: &'static str,
        }

        let mut memory = create_tab_memory();
        let disposed = Arc::new(AtomicUsize::new(0));
        let disposed_cb = Arc::clone(&disposed);

        let first = memory
            .ensure("tab", "prompt", move |cleanup| {
                cleanup.on_cleanup(move || {
                    disposed_cb.fetch_add(1, Ordering::SeqCst);
                });
                Boxed { value: "prompt" }
            })
            .clone();

        assert_eq!(
            memory.ensure("tab", "prompt", |_| Boxed { value: "other" }),
            &first
        );
        assert_eq!(memory.get::<Boxed>("tab", "prompt"), Some(&first));
        assert_eq!(memory.get::<Boxed>("missing", "prompt"), None);
        assert_ne!(
            memory.ensure("other", "prompt", |_| Boxed { value: "other" }),
            &first
        );

        memory.remove("tab");
        assert_eq!(disposed.load(Ordering::SeqCst), 1);
        assert_ne!(
            memory.ensure("tab", "prompt", |_| Boxed { value: "new" }),
            &first
        );
        memory.dispose();
    }

    #[test]
    fn closed_tab_stack_records_session_tabs_with_their_index() {
        let info = TabInfo {
            title: Some("Alpha".to_owned()),
            directory: Some("/project".to_owned()),
            prompted: Some(true),
        };
        let stack = push_closed_tab(&[], &wrapped_session("a"), 2, Some(info.clone()));
        assert_eq!(
            stack,
            vec![ClosedTab {
                tab: session_tab("a"),
                index: 2,
                info: Some(info),
            }]
        );
    }

    #[test]
    fn closed_tab_stack_ignores_draft_tabs() {
        let draft = Tab::Draft(DraftTab {
            draft_id: "d1".to_owned(),
            server: server(),
            directory: "/tmp".to_owned(),
            worktree: None,
            branch: None,
            mcp: None,
        });
        assert!(push_closed_tab(&[], &draft, 0, None).is_empty());
    }

    #[test]
    fn closed_tab_stack_caps_size() {
        let stack = (0..30).fold(Vec::new(), |acc, i| {
            push_closed_tab(&acc, &wrapped_session(&format!("s{i}")), i, None)
        });
        assert_eq!(stack.len(), 25);
        assert_eq!(stack[0].tab.session_id, "s5");
        assert_eq!(stack.last().unwrap().tab.session_id, "s29");
    }

    #[test]
    fn closed_tab_stack_keeps_only_newest_close_record_for_session() {
        let old = push_closed_tab(
            &[],
            &wrapped_session("a"),
            1,
            Some(TabInfo {
                title: Some("Old".to_owned()),
                directory: Some("/old".to_owned()),
                prompted: Some(true),
            }),
        );
        let new_info = TabInfo {
            title: Some("New".to_owned()),
            directory: Some("/new".to_owned()),
            prompted: Some(true),
        };
        let stack = push_closed_tab(&old, &wrapped_session("a"), 3, Some(new_info.clone()));
        assert_eq!(
            stack,
            vec![ClosedTab {
                tab: session_tab("a"),
                index: 3,
                info: Some(new_info),
            }]
        );
    }

    #[test]
    fn closed_tab_stack_pops_most_recently_closed_tab() {
        let stack = vec![
            ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            },
        ];
        let result = take_closed_tab(&stack, &[], None);
        assert_eq!(result.entry.unwrap().tab.session_id, "b");
        assert_eq!(
            result.stack,
            vec![ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            }]
        );
    }

    #[test]
    fn closed_tab_stack_skips_entries_whose_tab_is_already_open() {
        let stack = vec![
            ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            },
        ];
        let result = take_closed_tab(&stack, &[wrapped_session("b")], None);
        assert_eq!(result.entry.unwrap().tab.session_id, "a");
        assert!(result.stack.is_empty());
    }

    #[test]
    fn closed_tab_stack_lists_newest_to_oldest_and_excludes_open_tabs() {
        let stack = vec![
            ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            },
            ClosedTab {
                tab: session_tab("c"),
                index: 2,
                info: None,
            },
        ];
        let ids: Vec<String> = list_closed_tabs(&stack, &[wrapped_session("b")])
            .into_iter()
            .map(|e| e.tab.session_id)
            .collect();
        assert_eq!(ids, vec!["c", "a"]);
    }

    #[test]
    fn closed_tab_stack_deduplicates_previously_stored_close_records() {
        let stack = vec![
            ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            },
            ClosedTab {
                tab: session_tab("a"),
                index: 2,
                info: None,
            },
        ];
        let pairs: Vec<(String, usize)> = list_closed_tabs(&stack, &[])
            .into_iter()
            .map(|e| (e.tab.session_id, e.index))
            .collect();
        assert_eq!(pairs, vec![("a".to_owned(), 2), ("b".to_owned(), 1)]);
    }

    #[test]
    fn closed_tab_stack_takes_selected_tab_without_removing_newer_entries() {
        let stack = vec![
            ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            },
            ClosedTab {
                tab: session_tab("c"),
                index: 2,
                info: None,
            },
        ];
        let result = take_closed_tab(&stack, &[], Some(&session_tab("a")));
        assert_eq!(result.entry.unwrap().tab.session_id, "a");
        let remaining: Vec<String> = result
            .stack
            .into_iter()
            .map(|e| e.tab.session_id)
            .collect();
        assert_eq!(remaining, vec!["b", "c"]);
    }

    #[test]
    fn closed_tab_stack_returns_no_entry_when_everything_is_open_or_empty() {
        assert!(take_closed_tab(&[], &[], None).entry.is_none());
        let result = take_closed_tab(
            &[ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            }],
            &[wrapped_session("a")],
            None,
        );
        assert!(result.entry.is_none());
        assert!(result.stack.is_empty());
    }

    #[test]
    fn closed_tab_stack_purges_removed_sessions() {
        let stack = vec![
            ClosedTab {
                tab: session_tab("a"),
                index: 0,
                info: None,
            },
            ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            },
        ];
        assert_eq!(
            remove_closed_tabs(&stack, &server(), &["a"]),
            vec![ClosedTab {
                tab: session_tab("b"),
                index: 1,
                info: None,
            }]
        );
    }

    #[test]
    fn closed_tab_stack_does_not_navigate_when_background_tab_closes() {
        let tabs = [
            wrapped_session("a"),
            wrapped_session("b"),
            wrapped_session("c"),
        ];
        assert_eq!(next_tab_after_close(&tabs, 1, false), None);
        assert_eq!(
            next_tab_after_close(&tabs, 1, true),
            Some(Some(&wrapped_session("c")))
        );
        assert_eq!(
            next_tab_after_close(&[wrapped_session("a")], 0, true),
            Some(None)
        );
    }
}
