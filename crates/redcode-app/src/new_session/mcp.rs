//! 1:1 port of `packages/app/src/new-session/mcp.ts`.
//!
//! Manages draft-scoped MCP enable/disable selections on the new-session screen,
//! supporting preview worktree (`"create"`) deferral, immediate toggles for existing
//! directories, and pre-send `prepare()` verification with error toasts.

use crate::providers::connect::mcp::{
    McpControls, McpDirectoryAccessor, McpLocationRef, McpServerStatus, McpToggleHost,
    McpToggleInput, McpToggleMutation, use_mcp_toggle,
};
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::registry::ServerConnectionKey;
use crate::shell::notifications::toast::{AppToastOptions, ToastVariant, show_toast};
use crate::shell::tabs::tabs::{DraftMcp, DraftTabUpdate, Tab, TabsController};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

pub type WorktreeAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type LocationDirectoryAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type DraftMcpToastFn = Arc<dyn Fn(String, String) + Send + Sync>;

/// Input configuration matching `createDraftMcpControls`.
pub struct CreateDraftMcpControlsInput<H: McpToggleHost> {
    pub draft_id: String,
    pub worktree: WorktreeAccessorFn,
    pub server_key: ServerConnectionKey,
    pub location_directory: LocationDirectoryAccessorFn,
    pub tabs: Arc<Mutex<TabsController>>,
    pub host: Arc<H>,
    pub language: LanguageContext,
    /// Optional error toast hook (defaults to `shell::notifications::toast::show_toast`).
    pub on_error_toast: Option<DraftMcpToastFn>,
}

struct PendingEntry {
    id: u64,
    rx: watch::Receiver<Option<bool>>,
}

struct DraftMcpState {
    preparing: AtomicBool,
    next_pending_id: AtomicU64,
    pending: Mutex<HashMap<String, PendingEntry>>,
}

struct PreparingGuard<'a>(&'a AtomicBool);

impl Drop for PreparingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Controller returned by [`create_draft_mcp_controls`] (`DraftMcpControls` in `mcp.ts`).
pub struct DraftMcpControls<H: McpToggleHost + 'static> {
    draft_id: String,
    worktree: WorktreeAccessorFn,
    server_key: ServerConnectionKey,
    location_directory: LocationDirectoryAccessorFn,
    tabs: Arc<Mutex<TabsController>>,
    host: Arc<H>,
    toggle: Arc<McpToggleMutation<H>>,
    language: LanguageContext,
    on_error_toast: DraftMcpToastFn,
    state: Arc<DraftMcpState>,
}

impl<H: McpToggleHost + 'static> Clone for DraftMcpControls<H> {
    fn clone(&self) -> Self {
        Self {
            draft_id: self.draft_id.clone(),
            worktree: Arc::clone(&self.worktree),
            server_key: self.server_key.clone(),
            location_directory: Arc::clone(&self.location_directory),
            tabs: Arc::clone(&self.tabs),
            host: Arc::clone(&self.host),
            toggle: Arc::clone(&self.toggle),
            language: self.language.clone(),
            on_error_toast: Arc::clone(&self.on_error_toast),
            state: Arc::clone(&self.state),
        }
    }
}

impl<H: McpToggleHost + 'static> DraftMcpControls<H> {
    fn target_key(&self, worktree: &str) -> String {
        let loc_dir = (self.location_directory)();
        serde_json::to_string(&[self.server_key.as_str(), loc_dir.as_str(), worktree])
            .unwrap_or_default()
    }

    pub fn target(&self) -> String {
        let wt = (self.worktree)();
        self.target_key(&wt)
    }

    pub fn preview(&self) -> bool {
        (self.worktree)() == "create"
    }

    pub fn directory(&self) -> String {
        let selected = (self.worktree)();
        if selected == "main" || selected == "create" {
            (self.location_directory)()
        } else {
            selected
        }
    }

    pub fn states(&self) -> BTreeMap<String, bool> {
        let target = self.target();
        let tabs = self.tabs.lock().unwrap();
        tabs.store()
            .iter()
            .find_map(|tab| match tab {
                Tab::Draft(draft) if draft.draft_id == self.draft_id => draft
                    .mcp
                    .as_ref()
                    .filter(|mcp| mcp.target == target)
                    .map(|mcp| mcp.states.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub fn pending(&self) -> bool {
        if self.state.preparing.load(Ordering::SeqCst) {
            return true;
        }
        if self.preview() {
            return false;
        }
        let dir = self.directory();
        self.state.pending.lock().unwrap().contains_key(&dir)
    }

    /// Snapshots [`McpControls`] bound to this controller's live `change` handler.
    pub fn controls(&self) -> McpControls {
        let this = self.clone();
        McpControls {
            preview: self.preview(),
            states: self.states(),
            pending: self.pending(),
            change: Arc::new(move |name, enabled| {
                this.change(name, enabled);
            }),
        }
    }

    /// Records the user's MCP toggle on the draft and, for non-preview directories, kicks off an
    /// asynchronous toggle mutation tracked in `pending`.
    pub fn change(&self, name: &str, enabled: bool) {
        if self.pending() {
            return;
        }

        let mut next_states = self.states();
        next_states.insert(name.to_owned(), enabled);
        let target = self.target();
        self.tabs.lock().unwrap().update_draft(
            &self.draft_id,
            DraftTabUpdate {
                mcp: Some(Some(DraftMcp {
                    target,
                    states: next_states,
                })),
                ..DraftTabUpdate::default()
            },
        );

        if self.preview() {
            return;
        }

        let current = self.directory();
        let pending_id = self.state.next_pending_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = watch::channel(None);
        self.state
            .pending
            .lock()
            .unwrap()
            .insert(current.clone(), PendingEntry { id: pending_id, rx });

        let toggle = Arc::clone(&self.toggle);
        let state = Arc::clone(&self.state);
        let name_owned = name.to_owned();
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let ok = toggle
                    .mutate(McpToggleInput::Set {
                        name: name_owned,
                        enabled,
                        directory: Some(current.clone()),
                    })
                    .await
                    .is_ok();
                let _ = tx.send(Some(ok));
                let mut map = state.pending.lock().unwrap();
                if map.get(&current).is_some_and(|entry| entry.id == pending_id) {
                    map.remove(&current);
                }
            });
        } else {
            let _ = tx.send(Some(false));
            let mut map = self.state.pending.lock().unwrap();
            if map.get(&current).is_some_and(|entry| entry.id == pending_id) {
                map.remove(&current);
            }
        }
    }

    pub fn capture(&self) -> BTreeMap<String, bool> {
        self.states()
    }

    pub fn remember(&self, directory: &str, states: &BTreeMap<String, bool>) {
        let target = self.target_key(directory);
        self.tabs.lock().unwrap().update_draft(
            &self.draft_id,
            DraftTabUpdate {
                mcp: Some(Some(DraftMcp {
                    target,
                    states: states.clone(),
                })),
                ..DraftTabUpdate::default()
            },
        );
    }

    async fn await_pending(&self, directory: &str) -> Option<bool> {
        let mut rx = {
            let guard = self.state.pending.lock().unwrap();
            guard.get(directory).map(|entry| entry.rx.clone())
        }?;

        loop {
            if let Some(result) = *rx.borrow_and_update() {
                return Some(result);
            }
            if rx.changed().await.is_err() {
                return Some(false);
            }
        }
    }

    async fn apply(&self, directory: &str, states: &BTreeMap<String, bool>) -> Result<bool, String> {
        if let Some(ok) = self.await_pending(directory).await
            && !ok
        {
            return Ok(false);
        }

        if states.is_empty() {
            return Ok(true);
        }

        let loc = Some(McpLocationRef {
            directory: directory.to_owned(),
        });
        let catalog = self.host.list_mcp_servers(loc.clone()).await?;

        if let Some((missing_name, _)) = states
            .iter()
            .find(|(name, enabled)| **enabled && !catalog.iter().any(|s| s.name == **name))
        {
            let mut params = UiI18nParams::new();
            params.insert(
                "name".to_owned(),
                UiI18nParamValue::String(missing_name.clone()),
            );
            return Err(self
                .language
                .t("session.summary.mcp.unavailable", Some(&params)));
        }

        let mut tasks = Vec::new();
        for (name, &enabled) in states {
            let Some(server) = catalog.iter().find(|s| s.name == *name) else {
                continue;
            };
            let needs_change = if enabled {
                server.status != McpServerStatus::Connected
            } else {
                server.status != McpServerStatus::Disabled
            };
            if !needs_change {
                continue;
            }
            let toggle = Arc::clone(&self.toggle);
            let name_owned = name.clone();
            let dir_owned = directory.to_owned();
            tasks.push(tokio::spawn(async move {
                toggle
                    .mutate(McpToggleInput::Set {
                        name: name_owned,
                        enabled,
                        directory: Some(dir_owned),
                    })
                    .await
                    .is_ok()
            }));
        }

        let mut results = Vec::with_capacity(tasks.len());
        for task in tasks {
            results.push(task.await.unwrap_or(false));
        }
        if results.iter().any(|ok| !*ok) {
            return Ok(false);
        }

        let current = self.host.list_mcp_servers(loc).await?;
        let unresolved = states.iter().find(|(name, enabled)| {
            let status = current
                .iter()
                .find(|s| s.name == **name)
                .map(|s| &s.status);
            if **enabled {
                status != Some(&McpServerStatus::Connected)
            } else {
                status.is_some() && status != Some(&McpServerStatus::Disabled)
            }
        });

        let Some((unresolved_name, _)) = unresolved else {
            return Ok(true);
        };

        let status = current
            .iter()
            .find(|s| s.name == *unresolved_name)
            .map(|s| &s.status);
        let key = if status == Some(&McpServerStatus::NeedsAuth) {
            "session.summary.mcp.signInBeforeSend"
        } else {
            "session.summary.mcp.notReady"
        };
        let mut params = UiI18nParams::new();
        params.insert(
            "name".to_owned(),
            UiI18nParamValue::String(unresolved_name.clone()),
        );
        Err(self.language.t(key, Some(&params)))
    }

    pub async fn prepare(&self, directory: &str, states: &BTreeMap<String, bool>) -> bool {
        let has_pending = self.state.pending.lock().unwrap().contains_key(directory);
        if !has_pending && states.is_empty() {
            return true;
        }

        self.state.preparing.store(true, Ordering::SeqCst);
        let _guard = PreparingGuard(&self.state.preparing);

        match self.apply(directory, states).await {
            Ok(ready) => ready,
            Err(error) => {
                let title = self
                    .language
                    .t("session.summary.mcp.prepareFailed", None);
                (self.on_error_toast)(title, error);
                false
            }
        }
    }
}

pub fn create_draft_mcp_controls<H: McpToggleHost + 'static>(
    input: CreateDraftMcpControlsInput<H>,
) -> DraftMcpControls<H> {
    let worktree_for_dir = Arc::clone(&input.worktree);
    let loc_for_dir = Arc::clone(&input.location_directory);
    let dir_accessor: McpDirectoryAccessor = Arc::new(move || {
        let selected = worktree_for_dir();
        if selected == "main" || selected == "create" {
            Some(loc_for_dir())
        } else {
            Some(selected)
        }
    });

    let toggle = Arc::new(use_mcp_toggle(
        Arc::clone(&input.host),
        Some(dir_accessor),
        None,
    ));

    let on_error_toast: DraftMcpToastFn = input.on_error_toast.unwrap_or_else(|| {
        Arc::new(|title: String, description: String| {
            show_toast(AppToastOptions {
                variant: Some(ToastVariant::Error),
                title: Some(title),
                description: Some(description),
                ..AppToastOptions::default()
            });
        })
    });

    DraftMcpControls {
        draft_id: input.draft_id,
        worktree: input.worktree,
        server_key: input.server_key,
        location_directory: input.location_directory,
        tabs: input.tabs,
        host: input.host,
        toggle,
        language: input.language,
        on_error_toast,
        state: Arc::new(DraftMcpState {
            preparing: AtomicBool::new(false),
            next_pending_id: AtomicU64::new(1),
            pending: Mutex::new(HashMap::new()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::connect::mcp::{McpFuture, McpServerInfo};
    use crate::schema::integration::{Attempt, Info as IntegrationInfo};
    use crate::shell::tabs::tabs::NewDraftInput;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct MockHostState {
        list_responses: VecDeque<Vec<McpServerInfo>>,
        fallback_list: Vec<McpServerInfo>,
        synced: Vec<McpServerInfo>,
        events: Vec<String>,
        fail_connect: bool,
    }

    struct MockHost {
        state: Mutex<MockHostState>,
    }

    impl MockHost {
        fn new(state: MockHostState) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(state),
            })
        }
    }

    impl McpToggleHost for MockHost {
        fn default_directory(&self) -> Option<String> {
            Some("/repo".to_owned())
        }

        fn list_mcp_servers(
            &self,
            location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Vec<McpServerInfo>, String>> {
            let mut guard = self.state.lock().unwrap();
            let dir = location.map(|l| l.directory).unwrap_or_default();
            guard.events.push(format!("list:{dir}"));
            let items = guard
                .list_responses
                .pop_front()
                .unwrap_or_else(|| guard.fallback_list.clone());
            Box::pin(async move { Ok(items) })
        }

        fn connect_mcp(
            &self,
            server: String,
            location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            let mut guard = self.state.lock().unwrap();
            let dir = location.map(|l| l.directory).unwrap_or_default();
            guard.events.push(format!("connect:{server}:{dir}"));
            let fail = guard.fail_connect;
            Box::pin(async move {
                if fail {
                    Err("connect failed".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn disconnect_mcp(
            &self,
            server: String,
            location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            let mut guard = self.state.lock().unwrap();
            let dir = location.map(|l| l.directory).unwrap_or_default();
            guard.events.push(format!("disconnect:{server}:{dir}"));
            Box::pin(async { Ok(()) })
        }

        fn invalidate_mcp_servers(&self, _location: Option<&McpLocationRef>) {}

        fn sync_mcp_servers(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn cached_mcp_servers(
            &self,
            _location: Option<&McpLocationRef>,
        ) -> Option<Vec<McpServerInfo>> {
            Some(self.state.lock().unwrap().synced.clone())
        }

        fn get_integration(
            &self,
            _integration_id: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Option<IntegrationInfo>, String>> {
            Box::pin(async { Ok(None) })
        }

        fn connect_integration_oauth(
            &self,
            _integration_id: String,
            _method_id: String,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<Attempt, String>> {
            Box::pin(async { Err("none".to_owned()) })
        }

        fn open_external(&self, _url: &str) {}
        fn invalidate_mcp_resources(&self, _location: Option<&McpLocationRef>) {}

        fn sync_mcp_resources(
            &self,
            _location: Option<McpLocationRef>,
        ) -> McpFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn translate(&self, key: &str, _params: Option<&BTreeMap<String, String>>) -> String {
            key.to_owned()
        }

        fn show_error_toast(&self, _title: String, _description: String) {}
    }

    fn make_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            (
                "session.summary.mcp.prepareFailed",
                "Failed to prepare MCP servers",
            ),
            (
                "session.summary.mcp.unavailable",
                "MCP server {{name}} is unavailable",
            ),
            (
                "session.summary.mcp.signInBeforeSend",
                "Sign in to {{name}} before sending",
            ),
            (
                "session.summary.mcp.notReady",
                "MCP server {{name}} is not ready",
            ),
        ]);
        lang
    }

    #[tokio::test]
    async fn preview_worktree_defers_toggles_and_remember_retargets_draft() {
        let server_key = ServerConnectionKey::make("http://127.0.0.1:4096");
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let draft = tabs.lock().unwrap().new_draft(NewDraftInput {
            server: server_key.clone(),
            directory: "/repo".to_owned(),
            ..Default::default()
        });
        let wt = Arc::new(Mutex::new("create".to_owned()));
        let wt_ref = Arc::clone(&wt);

        let host = MockHost::new(MockHostState::default());
        let draft_mcp = create_draft_mcp_controls(CreateDraftMcpControlsInput {
            draft_id: draft.draft_id.clone(),
            worktree: Arc::new(move || wt_ref.lock().unwrap().clone()),
            server_key,
            location_directory: Arc::new(|| "/repo".to_owned()),
            tabs: Arc::clone(&tabs),
            host: Arc::clone(&host),
            language: make_language(),
            on_error_toast: Some(Arc::new(|_, _| {})),
        });

        assert!(draft_mcp.preview());
        assert_eq!(draft_mcp.directory(), "/repo");

        draft_mcp.change("docs", true);
        assert_eq!(
            draft_mcp.capture(),
            BTreeMap::from([("docs".to_owned(), true)])
        );
        // Preview mode must not call host MCP connect/disconnect.
        assert!(host.state.lock().unwrap().events.is_empty());

        // Switching to a created worktree directory and calling remember preserves choices under its target key.
        let captured = draft_mcp.capture();
        *wt.lock().unwrap() = "/repo/.worktrees/feat".to_owned();
        assert!(draft_mcp.states().is_empty());
        draft_mcp.remember("/repo/.worktrees/feat", &captured);
        assert_eq!(draft_mcp.directory(), "/repo/.worktrees/feat");
        assert_eq!(draft_mcp.states(), captured);
    }

    #[tokio::test]
    async fn prepare_connects_disconnects_and_verifies_final_status() {
        let server_key = ServerConnectionKey::make("http://127.0.0.1:4096");
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let draft = tabs.lock().unwrap().new_draft(NewDraftInput {
            server: server_key.clone(),
            directory: "/repo".to_owned(),
            ..Default::default()
        });

        let initial_catalog = vec![
            McpServerInfo {
                name: "docs".to_owned(),
                status: McpServerStatus::Disconnected,
                integration_id: None,
            },
            McpServerInfo {
                name: "legacy".to_owned(),
                status: McpServerStatus::Connected,
                integration_id: None,
            },
        ];
        let final_catalog = vec![
            McpServerInfo {
                name: "docs".to_owned(),
                status: McpServerStatus::Connected,
                integration_id: None,
            },
            McpServerInfo {
                name: "legacy".to_owned(),
                status: McpServerStatus::Disabled,
                integration_id: None,
            },
        ];

        // Sequence of list calls:
        // 1. apply initial catalog
        // 2 & 3. use_mcp_toggle list calls for docs + legacy
        // 4. apply post-toggle verification catalog
        let host = MockHost::new(MockHostState {
            list_responses: VecDeque::from([
                initial_catalog.clone(),
                initial_catalog.clone(),
                initial_catalog.clone(),
                final_catalog.clone(),
            ]),
            fallback_list: final_catalog.clone(),
            synced: final_catalog,
            ..Default::default()
        });

        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let draft_mcp = create_draft_mcp_controls(CreateDraftMcpControlsInput {
            draft_id: draft.draft_id,
            worktree: Arc::new(|| "main".to_owned()),
            server_key,
            location_directory: Arc::new(|| "/repo".to_owned()),
            tabs,
            host: Arc::clone(&host),
            language: make_language(),
            on_error_toast: Some(Arc::new(move |title, desc| {
                toasts_cb.lock().unwrap().push((title, desc));
            })),
        });

        // Empty states without pending succeeds immediately without calling list.
        assert!(draft_mcp.prepare("/repo", &BTreeMap::new()).await);
        assert!(host.state.lock().unwrap().events.is_empty());

        let desired = BTreeMap::from([("docs".to_owned(), true), ("legacy".to_owned(), false)]);
        assert!(draft_mcp.prepare("/repo", &desired).await);
        assert!(!draft_mcp.pending());
        assert!(toasts.lock().unwrap().is_empty());

        let events = host.state.lock().unwrap().events.clone();
        assert!(events.contains(&"connect:docs:/repo".to_owned()));
        assert!(events.contains(&"disconnect:legacy:/repo".to_owned()));
    }

    #[tokio::test]
    async fn prepare_shows_error_toast_for_missing_or_needs_auth_server() {
        let server_key = ServerConnectionKey::make("http://127.0.0.1:4096");
        let tabs = Arc::new(Mutex::new(TabsController::new()));
        let draft = tabs.lock().unwrap().new_draft(NewDraftInput {
            server: server_key.clone(),
            directory: "/repo".to_owned(),
            ..Default::default()
        });

        let toasts = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let toasts_cb = Arc::clone(&toasts);

        // Case 1: enabled server missing from catalog.
        let host_missing = MockHost::new(MockHostState::default());
        let controls_missing = create_draft_mcp_controls(CreateDraftMcpControlsInput {
            draft_id: draft.draft_id.clone(),
            worktree: Arc::new(|| "main".to_owned()),
            server_key: server_key.clone(),
            location_directory: Arc::new(|| "/repo".to_owned()),
            tabs: Arc::clone(&tabs),
            host: host_missing,
            language: make_language(),
            on_error_toast: Some(Arc::new(move |title, desc| {
                toasts_cb.lock().unwrap().push((title, desc));
            })),
        });

        let ok = controls_missing
            .prepare("/repo", &BTreeMap::from([("ghost".to_owned(), true)]))
            .await;
        assert!(!ok);
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![(
                "Failed to prepare MCP servers".to_owned(),
                "MCP server ghost is unavailable".to_owned()
            )]
        );

        // Case 2: server remains in needs_auth after toggle -> signInBeforeSend toast.
        toasts.lock().unwrap().clear();
        let toasts_cb2 = Arc::clone(&toasts);
        let auth_server = vec![McpServerInfo {
            name: "linear".to_owned(),
            status: McpServerStatus::NeedsAuth,
            integration_id: None,
        }];
        let host_auth = MockHost::new(MockHostState {
            fallback_list: auth_server.clone(),
            synced: auth_server,
            ..Default::default()
        });
        let controls_auth = create_draft_mcp_controls(CreateDraftMcpControlsInput {
            draft_id: draft.draft_id,
            worktree: Arc::new(|| "main".to_owned()),
            server_key,
            location_directory: Arc::new(|| "/repo".to_owned()),
            tabs,
            host: host_auth,
            language: make_language(),
            on_error_toast: Some(Arc::new(move |title, desc| {
                toasts_cb2.lock().unwrap().push((title, desc));
            })),
        });

        let ok = controls_auth
            .prepare("/repo", &BTreeMap::from([("linear".to_owned(), true)]))
            .await;
        assert!(!ok);
        assert_eq!(
            *toasts.lock().unwrap(),
            vec![(
                "Failed to prepare MCP servers".to_owned(),
                "Sign in to linear before sending".to_owned()
            )]
        );
    }
}
