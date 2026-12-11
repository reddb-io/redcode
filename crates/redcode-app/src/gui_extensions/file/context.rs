//! 1:1 port of `packages/gui-extensions/src/file/context.ts`.
//!
//! Pure per-window shared file extension state and context lookup (headless; no DOM/JSX).

use super::apps::OpenApp;
use crate::gui_extensions::sdk::{LineRange, Live, MountedSession};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub type LiveAccessorFn<T> = Arc<dyn Fn() -> Live<T> + Send + Sync>;
pub type RevealCallback = Arc<dyn Fn() + Send + Sync>;
pub type UnregisterReveal = Box<dyn FnOnce() + Send>;
pub type ActiveTabFn = Arc<dyn Fn(&MountedSession, &str) -> bool + Send + Sync>;
pub type OpenFileFn =
    Arc<dyn Fn(&MountedSession, &str, Option<OpenOptions>) + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TreeTab {
    #[default]
    Changes,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenTabMode {
    Open,
    Preview,
    Append,
    Select,
}

/// How `Layout.open` places a tab, matching `OpenOptions` in `packages/gui-extensions/src/sdk/host-apis.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tab: Option<OpenTabMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
}

/// An open-in-app request in flight: the app it opens, or `None` while none is.
pub trait OpenRequest: Send + Sync {
    fn app(&self) -> Option<OpenApp>;
    fn set(&self, app: Option<OpenApp>);
}

#[derive(Clone, Default)]
pub struct OpenRequestState {
    app: Arc<Mutex<Option<OpenApp>>>,
}

impl OpenRequestState {
    pub fn new() -> Self {
        Self::default()
    }
}

impl OpenRequest for OpenRequestState {
    fn app(&self) -> Option<OpenApp> {
        *self.app.lock().unwrap()
    }

    fn set(&self, app: Option<OpenApp>) {
        *self.app.lock().unwrap() = app;
    }
}

/// Shared tree tab state and the directory whose root listing the tree last refreshed.
#[derive(Clone, Default)]
pub struct FileTreeState {
    tab: Arc<Mutex<TreeTab>>,
    directory: Arc<Mutex<Option<String>>>,
}

impl FileTreeState {
    pub fn new(initial_tab: TreeTab) -> Self {
        Self {
            tab: Arc::new(Mutex::new(initial_tab)),
            directory: Arc::new(Mutex::new(None)),
        }
    }

    pub fn tab(&self) -> TreeTab {
        *self.tab.lock().unwrap()
    }

    pub fn set_tab(&self, tab: TreeTab) {
        *self.tab.lock().unwrap() = tab;
    }

    pub fn directory(&self) -> Option<String> {
        self.directory.lock().unwrap().clone()
    }

    pub fn set_directory(&self, directory: Option<String>) {
        *self.directory.lock().unwrap() = directory;
    }
}

/// The file browser's headless filter state, keyed per session.
#[derive(Clone, Default)]
pub struct FileFilterState {
    pending: Arc<AtomicBool>,
    values: Arc<Mutex<HashMap<String, String>>>,
    browsing: Arc<Mutex<HashMap<String, bool>>>,
}

impl FileFilterState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pending(&self) -> bool {
        self.pending.load(Ordering::SeqCst)
    }

    pub fn set_pending(&self, value: bool) {
        self.pending.store(value, Ordering::SeqCst);
    }

    pub fn get(&self, session: &str) -> String {
        self.values
            .lock()
            .unwrap()
            .get(session)
            .cloned()
            .unwrap_or_default()
    }

    pub fn set(&self, session: &str, value: impl Into<String>) {
        self.values
            .lock()
            .unwrap()
            .insert(session.to_owned(), value.into());
    }

    pub fn browsing(&self, session: &str) -> bool {
        self.browsing
            .lock()
            .unwrap()
            .get(session)
            .copied()
            .unwrap_or(false)
    }

    pub fn set_browsing(&self, session: &str, value: bool) {
        self.browsing
            .lock()
            .unwrap()
            .insert(session.to_owned(), value);
    }
}

/// The open-in-app choice. Desktop only.
#[derive(Clone)]
pub struct FileAppChoice {
    current: Arc<Mutex<OpenApp>>,
}

impl FileAppChoice {
    pub fn new(initial: OpenApp) -> Self {
        Self {
            current: Arc::new(Mutex::new(initial)),
        }
    }

    pub fn current(&self) -> OpenApp {
        *self.current.lock().unwrap()
    }

    pub fn set(&self, app: OpenApp) {
        *self.current.lock().unwrap() = app;
    }
}

type HandoffEntries = HashMap<String, BTreeMap<String, Option<LineRange>>>;
type RevealHandlers = HashMap<(String, String), (u64, RevealCallback)>;

/// The last selection of each file tab, readable before a session's file view state loads.
/// Distinguishes missing (`None`), explicitly cleared (`Some(None)`), and selected (`Some(Some(range))`).
#[derive(Clone, Default)]
pub struct FileHandoffState {
    entries: Arc<Mutex<HandoffEntries>>,
}

impl FileHandoffState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, session: &str, path: &str) -> Option<Option<LineRange>> {
        self.entries
            .lock()
            .unwrap()
            .get(session)
            .and_then(|files| files.get(path).copied())
    }

    pub fn set(&self, session: &str, files: BTreeMap<String, Option<LineRange>>) {
        self.entries
            .lock()
            .unwrap()
            .insert(session.to_owned(), files);
    }
}

/// Reveals a selected line range on a mounted file view when a link action targets it.
#[derive(Clone, Default)]
pub struct FileRevealState {
    handlers: Arc<Mutex<RevealHandlers>>,
    next_id: Arc<AtomicU64>,
}

impl FileRevealState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &self,
        session: &str,
        path: &str,
        run: RevealCallback,
    ) -> UnregisterReveal {
        let key = (session.to_owned(), path.to_owned());
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        self.handlers.lock().unwrap().insert(key.clone(), (id, run));

        let handlers = Arc::clone(&self.handlers);
        Box::new(move || {
            let mut map = handlers.lock().unwrap();
            if map.get(&key).is_some_and(|(current_id, _)| *current_id == id) {
                map.remove(&key);
            }
        })
    }

    pub fn run(&self, session: &str, path: &str) {
        let callback = self
            .handlers
            .lock()
            .unwrap()
            .get(&(session.to_owned(), path.to_owned()))
            .map(|(_, cb)| Arc::clone(cb));
        if let Some(cb) = callback {
            cb();
        }
    }
}

/// Per-window file state that setup owns and its lazily loaded views share.
pub struct FileShared<C = (), B = ()> {
    pub changes: LiveAccessorFn<C>,
    pub browser: LiveAccessorFn<B>,
    pub tree: FileTreeState,
    pub filter: FileFilterState,
    /// Open-in-app availability checks, one per app for the window's lifetime.
    pub installed: Arc<Mutex<BTreeMap<String, bool>>>,
    /// The open-in-app choice. Desktop only.
    pub app: Option<FileAppChoice>,
    /// The "Open in" buttons' request in flight, shared across tab switches.
    pub request: Arc<dyn OpenRequest>,
    pub handoff: FileHandoffState,
    pub reveal: FileRevealState,
    active_fn: ActiveTabFn,
    open_fn: OpenFileFn,
}

impl<C, B> FileShared<C, B> {
    pub fn new(
        changes: LiveAccessorFn<C>,
        browser: LiveAccessorFn<B>,
        app: Option<FileAppChoice>,
        request: Arc<dyn OpenRequest>,
        active_fn: ActiveTabFn,
        open_fn: OpenFileFn,
    ) -> Self {
        Self {
            changes,
            browser,
            tree: FileTreeState::default(),
            filter: FileFilterState::default(),
            installed: Arc::new(Mutex::new(BTreeMap::new())),
            app,
            request,
            handoff: FileHandoffState::default(),
            reveal: FileRevealState::default(),
            active_fn,
            open_fn,
        }
    }

    /// The tab is the session's selected side tab.
    pub fn active(&self, session: &MountedSession, id: &str) -> bool {
        (self.active_fn)(session, id)
    }

    pub fn open(&self, session: &MountedSession, path: &str, options: Option<OpenOptions>) {
        (self.open_fn)(session, path, options);
    }
}

/// Typed context container mirroring `export const FileContext = createContext<FileShared>()`.
pub struct FileContext<C = (), B = ()> {
    value: Option<Arc<FileShared<C, B>>>,
}

impl<C, B> Default for FileContext<C, B> {
    fn default() -> Self {
        Self { value: None }
    }
}

impl<C, B> FileContext<C, B> {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn provide(shared: Arc<FileShared<C, B>>) -> Self {
        Self {
            value: Some(shared),
        }
    }

    pub fn get(&self) -> Option<Arc<FileShared<C, B>>> {
        self.value.as_ref().map(Arc::clone)
    }
}

/// Returns the shared file state from `FileContext`, or fails if used outside the file extension.
pub fn use_shared<C, B>(context: &FileContext<C, B>) -> Result<Arc<FileShared<C, B>>> {
    match context.get() {
        Some(value) => Ok(value),
        None => bail!("File views render inside the file extension"),
    }
}

/// A provider's value while it is active; views that only show its data render nothing from it otherwise.
pub fn current<T>(live: &Live<T>) -> Option<&T> {
    match live {
        Live::Active { value, .. } => Some(value),
        Live::Pending | Live::Inactive { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    type OpenedLog = Arc<Mutex<Vec<(String, String, Option<OpenOptions>)>>>;

    fn sample_shared() -> (Arc<FileShared<String, i32>>, OpenedLog) {
        let opened: OpenedLog = Arc::new(Mutex::new(Vec::new()));
        let opened_ref = Arc::clone(&opened);
        let shared = Arc::new(FileShared::new(
            Arc::new(|| Live::Active {
                value: "changes-live".to_owned(),
                generation: 1,
            }),
            Arc::new(|| Live::Pending),
            Some(FileAppChoice::new(OpenApp::Vscode)),
            Arc::new(OpenRequestState::new()),
            Arc::new(|session, id| session.key == "s1" && id == "tab-1"),
            Arc::new(move |session, path, options| {
                opened_ref
                    .lock()
                    .unwrap()
                    .push((session.key.clone(), path.to_owned(), options));
            }),
        ));
        (shared, opened)
    }

    #[test]
    fn use_shared_requires_provided_context_with_exact_error() {
        let empty: FileContext<String, i32> = FileContext::empty();
        let err = use_shared(&empty).err().unwrap();
        assert_eq!(
            err.to_string(),
            "File views render inside the file extension"
        );

        let (shared_in, opened) = sample_shared();
        let provided = FileContext::provide(shared_in);
        let shared = use_shared(&provided).unwrap();
        let session = MountedSession {
            key: "s1".to_owned(),
        };
        assert!(shared.active(&session, "tab-1"));
        assert!(!shared.active(&session, "tab-2"));

        let opts = OpenOptions {
            tab: Some(OpenTabMode::Preview),
            background: Some(true),
        };
        shared.open(&session, "src/lib.rs", Some(opts));
        assert_eq!(
            *opened.lock().unwrap(),
            vec![("s1".to_owned(), "src/lib.rs".to_owned(), Some(opts))]
        );
        assert_eq!(current(&(shared.changes)()).map(String::as_str), Some("changes-live"));
        assert_eq!(current(&(shared.browser)()), None);
    }

    #[test]
    fn current_returns_value_only_when_live_is_active() {
        let active = Live::Active {
            value: 42,
            generation: 3,
        };
        let pending: Live<i32> = Live::Pending;
        let inactive: Live<i32> = Live::Inactive {
            reason: "disabled".to_owned(),
        };

        assert_eq!(current(&active), Some(&42));
        assert_eq!(current(&pending), None);
        assert_eq!(current(&inactive), None);
    }

    #[test]
    fn shared_substates_track_tree_filter_handoff_request_and_reveal() {
        let (shared, _) = sample_shared();

        assert_eq!(shared.tree.tab(), TreeTab::Changes);
        shared.tree.set_tab(TreeTab::All);
        shared.tree.set_directory(Some("/repo".to_owned()));
        assert_eq!(shared.tree.tab(), TreeTab::All);
        assert_eq!(shared.tree.directory().as_deref(), Some("/repo"));

        assert!(!shared.filter.pending());
        shared.filter.set_pending(true);
        shared.filter.set("s1", "main.rs");
        shared.filter.set_browsing("s1", true);
        assert!(shared.filter.pending());
        assert_eq!(shared.filter.get("s1"), "main.rs");
        assert!(shared.filter.browsing("s1"));
        assert_eq!(shared.filter.get("s2"), "");
        assert!(!shared.filter.browsing("s2"));

        assert_eq!(shared.request.app(), None);
        shared.request.set(Some(OpenApp::Cursor));
        assert_eq!(shared.request.app(), Some(OpenApp::Cursor));
        shared.request.set(None);
        assert_eq!(shared.request.app(), None);

        let range = LineRange { start: 10, end: 20 };
        let mut files = BTreeMap::new();
        files.insert("src/a.rs".to_owned(), Some(range));
        files.insert("src/b.rs".to_owned(), None);
        shared.handoff.set("s1", files);
        assert_eq!(shared.handoff.get("s1", "src/a.rs"), Some(Some(range)));
        assert_eq!(shared.handoff.get("s1", "src/b.rs"), Some(None));
        assert_eq!(shared.handoff.get("s1", "src/missing.rs"), None);

        let hits = Arc::new(AtomicUsize::new(0));
        let hits_a = Arc::clone(&hits);
        let unreg_a = shared.reveal.register(
            "s1",
            "src/a.rs",
            Arc::new(move || {
                hits_a.fetch_add(1, Ordering::SeqCst);
            }),
        );
        shared.reveal.run("s1", "src/a.rs");
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Re-registering replaces handler; old unregister must not remove the new one.
        let hits_b = Arc::clone(&hits);
        let unreg_b = shared.reveal.register(
            "s1",
            "src/a.rs",
            Arc::new(move || {
                hits_b.fetch_add(10, Ordering::SeqCst);
            }),
        );
        unreg_a();
        shared.reveal.run("s1", "src/a.rs");
        assert_eq!(hits.load(Ordering::SeqCst), 11);

        unreg_b();
        shared.reveal.run("s1", "src/a.rs");
        assert_eq!(hits.load(Ordering::SeqCst), 11);
    }
}
