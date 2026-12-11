//! 1:1 port of `packages/app/src/session/timeline/cache.ts`.
//!
//! Caches detached timeline views per scoped session key (`max_entries = 16`), freezes
//! detached inputs until a session becomes active again, clears cached views when the
//! workspace scope changes, and prunes detached views whose tabs are closed.

use crate::runtime::server::persistence::ServerKey;
use crate::runtime::server::scope::SessionStateKey;
use crate::runtime::server::scoped_cache::{
    ScopedCache, ScopedCacheOptions, create_scoped_cache,
};
use crate::schema::session::Info as SessionInfo;
use crate::schema::session_message::Info as SessionMessageInfo;
use crate::session::session_layout::SessionRouteParams;
use crate::session::timeline::controller::TimelineSessionSource;
use crate::session_ui::timeline::projection::SessionStatus as ProjectionSessionStatus;
use crate::shell::tabs::tabs::Tab;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Maximum number of retained timeline view entries before LRU eviction (`maxEntries: 16`).
pub const TIMELINE_CACHE_MAX_ENTRIES: usize = 16;

pub type OptionalStringAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type SessionKeyAccessor = Arc<dyn Fn() -> SessionStateKey + Send + Sync>;
pub type BoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type ParamsAccessor = Arc<dyn Fn() -> SessionRouteParams + Send + Sync>;
pub type SessionInfoAccessor = Arc<dyn Fn() -> Option<SessionInfo> + Send + Sync>;
pub type SessionStatusAccessor = Arc<dyn Fn() -> ProjectionSessionStatus + Send + Sync>;
pub type MessagesAccessor = Arc<dyn Fn() -> Vec<SessionMessageInfo> + Send + Sync>;
pub type SessionRootFn = Arc<dyn Fn(&str) -> String + Send + Sync>;
pub type TabsReadyAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type TabsStoreAccessor = Arc<dyn Fn() -> Vec<Tab> + Send + Sync>;
pub type CleanupFn = Box<dyn FnOnce() + Send>;

type CacheFactory<V> = Box<dyn FnMut(&str) -> TimelineCacheEntry<V> + Send>;

/// Reactive accessor that retains its previous value while `active()` is `false`
/// and refreshes from `read()` while `active()` is `true` (mirrors `select` in `cache.ts`).
#[derive(Clone)]
pub struct RetainedMemo<T> {
    active: BoolAccessor,
    read: Arc<dyn Fn() -> T + Send + Sync>,
    last: Arc<Mutex<T>>,
}

impl<T: Clone + Send + Sync + 'static> RetainedMemo<T> {
    pub fn new(active: BoolAccessor, read: Arc<dyn Fn() -> T + Send + Sync>) -> Self {
        let initial = read();
        Self {
            active,
            read,
            last: Arc::new(Mutex::new(initial)),
        }
    }

    /// Reads the latest value when active, or returns the retained snapshot while detached.
    pub fn get(&self) -> T {
        if (self.active)() {
            let next = (self.read)();
            *self.last.lock().unwrap() = next.clone();
            next
        } else {
            self.last.lock().unwrap().clone()
        }
    }

    /// Refreshes the retained snapshot if the owning view is currently active.
    pub fn sync(&self) {
        if (self.active)() {
            let next = (self.read)();
            *self.last.lock().unwrap() = next;
        }
    }
}

/// Reactive session inputs consumed by [`create_timeline_cache`], mirroring
/// `TimelineSessionSource & { identity: { workspaceKey: Accessor<string> } }`.
#[derive(Clone)]
pub struct TimelineCacheSessionInput {
    pub params: ParamsAccessor,
    pub session_id: OptionalStringAccessor,
    pub workspace_key: SessionKeyAccessor,
    pub session_key: SessionKeyAccessor,
    pub info: SessionInfoAccessor,
    pub parent: SessionInfoAccessor,
    pub parent_id: OptionalStringAccessor,
    pub status: SessionStatusAccessor,
    pub messages: MessagesAccessor,
}

/// Optional open-tabs context used to prune detached cached sessions whose tabs were closed.
#[derive(Clone)]
pub struct TimelineCacheTabsContext {
    pub server_key: ServerKey,
    pub tabs_ready: TabsReadyAccessor,
    pub tabs_store: TabsStoreAccessor,
    pub session_root: SessionRootFn,
}

/// Detached-safe view of a session passed to the `render` callback inside a cached owner root.
#[derive(Clone)]
pub struct CachedTimelineSource {
    params: ParamsAccessor,
    session_id: Option<String>,
    session_key: SessionStateKey,
    info: RetainedMemo<Option<SessionInfo>>,
    parent: RetainedMemo<Option<SessionInfo>>,
    parent_id: RetainedMemo<Option<String>>,
    status: RetainedMemo<ProjectionSessionStatus>,
    messages: RetainedMemo<Vec<SessionMessageInfo>>,
}

impl CachedTimelineSource {
    pub fn params(&self) -> SessionRouteParams {
        (self.params)()
    }

    pub fn session_id(&self) -> Option<&str> {
        self.session_id.as_deref()
    }

    pub fn session_key(&self) -> &SessionStateKey {
        &self.session_key
    }

    pub fn info(&self) -> Option<SessionInfo> {
        self.info.get()
    }

    pub fn parent(&self) -> Option<SessionInfo> {
        self.parent.get()
    }

    pub fn parent_id(&self) -> Option<String> {
        self.parent_id.get()
    }

    pub fn status(&self) -> ProjectionSessionStatus {
        self.status.get()
    }

    pub fn messages(&self) -> Vec<SessionMessageInfo> {
        self.messages.get()
    }

    pub fn sync(&self) {
        self.info.sync();
        self.parent.sync();
        self.parent_id.sync();
        self.status.sync();
        self.messages.sync();
    }

    pub fn snapshot(&self) -> TimelineSessionSource {
        TimelineSessionSource {
            params: self.params(),
            session_id: self.session_id.clone(),
            session_key: self.session_key.clone(),
            info: self.info(),
            parent: self.parent(),
            parent_id: self.parent_id(),
            status: self.status(),
            messages: self.messages(),
        }
    }
}

/// Owner scope passed to `render`, mirroring SolidJS `createRoot` / `onCleanup`.
#[derive(Default)]
pub struct TimelineCacheOwner {
    cleanups: Vec<CleanupFn>,
}

impl TimelineCacheOwner {
    pub fn on_cleanup(&mut self, cleanup: impl FnOnce() + Send + 'static) {
        self.cleanups.push(Box::new(cleanup));
    }
}

struct TimelineCacheEntry<V> {
    value: V,
    source: CachedTimelineSource,
    cleanups: Arc<Mutex<Vec<CleanupFn>>>,
    disposed: Arc<AtomicBool>,
}

impl<V: Clone> Clone for TimelineCacheEntry<V> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            source: self.source.clone(),
            cleanups: Arc::clone(&self.cleanups),
            disposed: Arc::clone(&self.disposed),
        }
    }
}

impl<V> TimelineCacheEntry<V> {
    fn dispose(&self) {
        if self.disposed.swap(true, Ordering::SeqCst) {
            return;
        }
        let pending = std::mem::take(&mut *self.cleanups.lock().unwrap());
        for cleanup in pending {
            cleanup();
        }
    }
}

struct TimelineCacheInner<V> {
    session: TimelineCacheSessionInput,
    tabs: Option<TimelineCacheTabsContext>,
    sessions: Arc<Mutex<HashMap<String, String>>>,
    workspace: SessionStateKey,
    cache: ScopedCache<TimelineCacheEntry<V>, CacheFactory<V>>,
}

/// Cached timeline view controller returned by [`create_timeline_cache`].
pub struct TimelineCache<V> {
    inner: Arc<Mutex<TimelineCacheInner<V>>>,
}

impl<V> Clone for TimelineCache<V> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<V: Clone + Send + Sync + 'static> TimelineCache<V> {
    /// Synchronizes the current workspace scope, clearing all cached entries when it changes.
    /// Mirrors `createComputed(on(session.identity.workspaceKey, syncWorkspace, { defer: true }))`.
    pub fn sync_workspace(&self) -> bool {
        let mut guard = self.inner.lock().unwrap();
        let key = (guard.session.workspace_key)();
        if guard.workspace == key {
            return false;
        }
        guard.workspace = key;
        guard.cache.clear();
        true
    }

    /// Prunes detached cached entries whose sessions are no longer current or open in any tab.
    pub fn sync_open_tabs(&self) {
        let mut guard = self.inner.lock().unwrap();
        let Some(ref tabs) = guard.tabs else {
            return;
        };
        if !(tabs.tabs_ready)() {
            return;
        }
        let current = (guard.session.session_id)();
        let mut open = HashSet::new();
        for tab in (tabs.tabs_store)() {
            if let Tab::Session(session_tab) = tab
                && session_tab.server == tabs.server_key
            {
                open.insert((tabs.session_root)(&session_tab.session_id));
                if let Some(ref route_id) = session_tab.route_session_id
                    && !route_id.is_empty()
                {
                    open.insert((tabs.session_root)(route_id));
                }
            }
        }

        let tracked: Vec<(String, String)> = guard
            .sessions
            .lock()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let to_delete: Vec<String> = tracked
            .into_iter()
            .filter_map(|(key, id)| {
                let is_current = current.as_deref() == Some(id.as_str());
                let is_open = open.contains(&(tabs.session_root)(&id));
                if is_current || is_open {
                    None
                } else {
                    Some(key)
                }
            })
            .collect();

        for key in to_delete {
            guard.cache.delete(&key);
        }
    }

    /// Returns (or creates and caches) the timeline view for the active session key.
    /// Clears stale workspace entries first if the workspace changed before `sync_workspace` ran.
    pub fn get(&self) -> V {
        let mut guard = self.inner.lock().unwrap();
        let next_workspace = (guard.session.workspace_key)();
        if guard.workspace != next_workspace {
            guard.workspace = next_workspace;
            guard.cache.clear();
        }
        let key = (guard.session.session_key)();
        let entry = guard.cache.get(key.as_str());
        entry.source.sync();
        entry.value.clone()
    }

    /// Disposes all cached view owners (`onCleanup(cache.clear)`).
    pub fn dispose(&self) {
        self.inner.lock().unwrap().cache.clear();
    }
}

/// Creates a workspace-scoped LRU cache of timeline views (`createTimelineCache`).
pub fn create_timeline_cache<V, R>(
    session: TimelineCacheSessionInput,
    render: R,
    visible: BoolAccessor,
    tabs: Option<TimelineCacheTabsContext>,
) -> TimelineCache<V>
where
    V: Clone + Send + Sync + 'static,
    R: Fn(CachedTimelineSource, BoolAccessor, &mut TimelineCacheOwner) -> V + Send + Sync + 'static,
{
    let sessions: Arc<Mutex<HashMap<String, String>>> = Arc::new(Mutex::new(HashMap::new()));
    let workspace = (session.workspace_key)();
    let render = Arc::new(render);

    let session_for_create = session.clone();
    let sessions_for_create = Arc::clone(&sessions);
    let visible_for_create = Arc::clone(&visible);
    let render_for_create = Arc::clone(&render);

    let factory: CacheFactory<V> = Box::new(move |key: &str| {
        let id = (session_for_create.session_id)();
        if let Some(ref sid) = id
            && !sid.is_empty()
        {
            sessions_for_create
                .lock()
                .unwrap()
                .insert(key.to_owned(), sid.clone());
        }
        let session_key = (session_for_create.session_key)();
        let key_owned = key.to_owned();
        let visible_reader = Arc::clone(&visible_for_create);
        let session_key_reader = Arc::clone(&session_for_create.session_key);
        let active: BoolAccessor =
            Arc::new(move || visible_reader() && session_key_reader().as_str() == key_owned);

        let source = CachedTimelineSource {
            params: Arc::clone(&session_for_create.params),
            session_id: id,
            session_key,
            info: RetainedMemo::new(Arc::clone(&active), Arc::clone(&session_for_create.info)),
            parent: RetainedMemo::new(Arc::clone(&active), Arc::clone(&session_for_create.parent)),
            parent_id: RetainedMemo::new(
                Arc::clone(&active),
                Arc::clone(&session_for_create.parent_id),
            ),
            status: RetainedMemo::new(Arc::clone(&active), Arc::clone(&session_for_create.status)),
            messages: RetainedMemo::new(
                Arc::clone(&active),
                Arc::clone(&session_for_create.messages),
            ),
        };

        let mut owner = TimelineCacheOwner::default();
        let value = render_for_create(source.clone(), active, &mut owner);
        TimelineCacheEntry {
            value,
            source,
            cleanups: Arc::new(Mutex::new(owner.cleanups)),
            disposed: Arc::new(AtomicBool::new(false)),
        }
    });

    let sessions_for_dispose = Arc::clone(&sessions);
    let cache = create_scoped_cache(
        factory,
        ScopedCacheOptions {
            max_entries: Some(TIMELINE_CACHE_MAX_ENTRIES),
            dispose: Some(Box::new(move |entry: TimelineCacheEntry<V>, key: &str| {
                sessions_for_dispose.lock().unwrap().remove(key);
                entry.dispose();
            })),
            ..Default::default()
        },
    );

    TimelineCache {
        inner: Arc::new(Mutex::new(TimelineCacheInner {
            session,
            tabs,
            sessions,
            workspace,
            cache,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::scope::{ServerScope, SessionRouteKey};
    use crate::schema::location;
    use crate::schema::money::USD;
    use crate::schema::project;
    use crate::schema::schema::{AbsolutePath, DateTimeUtcFromMillis};
    use crate::schema::session::Time;
    use crate::schema::session_id::SessionID;
    use crate::schema::session_message::{self, CreatedTime, User};
    use crate::schema::token_usage;
    use crate::shell::tabs::tabs::SessionTab;
    use serde_json::Value;
    use std::sync::atomic::AtomicUsize;

    fn sid(id: &str) -> SessionID {
        serde_json::from_value(Value::String(id.to_owned())).unwrap()
    }

    fn user_msg(id: &str, text: &str, created: i64) -> SessionMessageInfo {
        SessionMessageInfo::User(User {
            id: session_message::ID::make(id),
            metadata: None,
            time: CreatedTime {
                created: DateTimeUtcFromMillis(created),
            },
            text: text.to_owned(),
            files: None,
            agents: None,
            skills: None,
        })
    }

    fn message_ids(messages: &[SessionMessageInfo]) -> String {
        messages
            .iter()
            .map(|m| match m {
                SessionMessageInfo::User(u) => u.id.as_str(),
                SessionMessageInfo::Assistant(a) => a.id.as_str(),
                SessionMessageInfo::Compaction(c) => match c.as_ref() {
                    crate::schema::session_message::Compaction::Running(r) => r.id.as_str(),
                    crate::schema::session_message::Compaction::Completed(done) => done.id.as_str(),
                    crate::schema::session_message::Compaction::Failed(f) => f.id.as_str(),
                },
                SessionMessageInfo::Shell(s) => s.id.as_str(),
                SessionMessageInfo::System(s) => s.id.as_str(),
                SessionMessageInfo::Synthetic(s) => s.id.as_str(),
                SessionMessageInfo::Skill(s) => s.id.as_str(),
                SessionMessageInfo::Idle(i) => i.id.as_str(),
                SessionMessageInfo::AgentSwitched(a) => a.id.as_str(),
                SessionMessageInfo::ModelSwitched(m) => m.id.as_str(),
                SessionMessageInfo::LocationSwitched(l) => l.id.as_str(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn make_info(id: &str, directory: &str) -> SessionInfo {
        SessionInfo {
            id: sid(id),
            parent_id: None,
            fork: None,
            project_id: project::ID::new("project"),
            agent: None,
            model: None,
            cost: USD::ZERO,
            tokens: token_usage::Info::default(),
            outcome: None,
            time: Time {
                created: DateTimeUtcFromMillis(1),
                updated: DateTimeUtcFromMillis(1),
                idle: None,
                viewed: None,
                archived: None,
            },
            title: None,
            share: None,
            location: location::Ref {
                directory: AbsolutePath::new(directory),
                workspace_id: None,
            },
            subpath: None,
            metadata: None,
            permissions: None,
            revert: None,
        }
    }

    struct TestState {
        id: String,
        directory: String,
        visible: bool,
        messages: HashMap<String, Vec<SessionMessageInfo>>,
    }

    #[derive(Clone)]
    struct ViewRecord {
        instance_id: usize,
        active: BoolAccessor,
        source: CachedTimelineSource,
    }

    impl ViewRecord {
        fn is_active(&self) -> bool {
            (self.active)()
        }

        fn data_messages(&self) -> String {
            message_ids(&self.source.messages())
        }
    }

    struct Harness {
        state: Arc<Mutex<TestState>>,
        cache: TimelineCache<usize>,
        views: Arc<Mutex<HashMap<String, ViewRecord>>>,
        disposed: Arc<Mutex<Vec<String>>>,
    }

    impl Harness {
        fn setup(tabs: Option<TimelineCacheTabsContext>) -> Self {
            let mut initial_messages = HashMap::new();
            initial_messages.insert(
                "ses_a".to_owned(),
                vec![user_msg("msg_a", "First session", 1)],
            );
            initial_messages.insert(
                "ses_b".to_owned(),
                vec![user_msg("msg_b", "Second session", 2)],
            );

            let state = Arc::new(Mutex::new(TestState {
                id: "ses_a".to_owned(),
                directory: "/repo".to_owned(),
                visible: true,
                messages: initial_messages,
            }));
            let views = Arc::new(Mutex::new(HashMap::new()));
            let disposed = Arc::new(Mutex::new(Vec::new()));
            let next_instance = Arc::new(AtomicUsize::new(1));

            let s_params = Arc::clone(&state);
            let s_id = Arc::clone(&state);
            let s_ws = Arc::clone(&state);
            let s_sk = Arc::clone(&state);
            let s_info = Arc::clone(&state);
            let s_msgs = Arc::clone(&state);
            let s_vis = Arc::clone(&state);

            let views_cb = Arc::clone(&views);
            let disposed_cb = Arc::clone(&disposed);

            let cache = create_timeline_cache(
                TimelineCacheSessionInput {
                    params: Arc::new(move || SessionRouteParams {
                        id: Some(s_params.lock().unwrap().id.clone()),
                    }),
                    session_id: Arc::new(move || Some(s_id.lock().unwrap().id.clone())),
                    workspace_key: Arc::new(move || {
                        let dir = s_ws.lock().unwrap().directory.clone();
                        let route = SessionRouteKey::from_route(Some(&dir), None).unwrap();
                        SessionStateKey::from(&ServerScope::local(), &route).unwrap()
                    }),
                    session_key: Arc::new(move || {
                        let guard = s_sk.lock().unwrap();
                        let route =
                            SessionRouteKey::from_route(Some(&guard.directory), Some(&guard.id))
                                .unwrap();
                        SessionStateKey::from(&ServerScope::local(), &route).unwrap()
                    }),
                    info: Arc::new(move || {
                        let guard = s_info.lock().unwrap();
                        Some(make_info(&guard.id, &guard.directory))
                    }),
                    parent: Arc::new(|| None),
                    parent_id: Arc::new(|| None),
                    status: Arc::new(|| ProjectionSessionStatus::Idle),
                    messages: Arc::new(move || {
                        let guard = s_msgs.lock().unwrap();
                        guard.messages.get(&guard.id).cloned().unwrap_or_default()
                    }),
                },
                move |source, active, owner| {
                    let id = source.session_id().unwrap().to_owned();
                    let instance_id = next_instance.fetch_add(1, Ordering::SeqCst);
                    views_cb.lock().unwrap().insert(
                        id.clone(),
                        ViewRecord {
                            instance_id,
                            active,
                            source,
                        },
                    );
                    let disposed_inner = Arc::clone(&disposed_cb);
                    owner.on_cleanup(move || {
                        disposed_inner.lock().unwrap().push(id);
                    });
                    instance_id
                },
                Arc::new(move || s_vis.lock().unwrap().visible),
                tabs,
            );

            Self {
                state,
                cache,
                views,
                disposed,
            }
        }

        fn set_id(&self, id: &str) {
            self.state.lock().unwrap().id = id.to_owned();
        }

        fn set_directory(&self, dir: &str) {
            self.state.lock().unwrap().directory = dir.to_owned();
            self.cache.sync_workspace();
        }

        fn set_visible(&self, visible: bool) {
            self.state.lock().unwrap().visible = visible;
        }

        fn set_messages(&self, id: &str, msgs: Vec<SessionMessageInfo>) {
            self.state
                .lock()
                .unwrap()
                .messages
                .insert(id.to_owned(), msgs);
        }

        fn view(&self, id: &str) -> ViewRecord {
            self.views.lock().unwrap().get(id).cloned().unwrap()
        }

        fn disposed_ids(&self) -> Vec<String> {
            self.disposed.lock().unwrap().clone()
        }
    }

    #[test]
    fn reuses_a_session_view_and_refreshes_its_own_history_when_selected_again() {
        let input = Harness::setup(None);

        let first = input.cache.get();
        input.set_id("ses_b");
        let second = input.cache.get();
        assert_ne!(second, first);
        assert!(!input.view("ses_a").is_active());
        assert_eq!(input.view("ses_a").data_messages(), "msg_a");
        assert_eq!(input.view("ses_b").data_messages(), "msg_b");

        input.set_messages(
            "ses_a",
            vec![user_msg("msg_c", "Updated while inactive", 3)],
        );
        input.set_id("ses_a");
        assert_eq!(input.cache.get(), first);
        assert!(input.view("ses_a").is_active());
        assert_eq!(input.view("ses_a").data_messages(), "msg_c");
        assert_eq!(input.view("ses_b").data_messages(), "msg_b");
        assert!(input.disposed_ids().is_empty());

        input.cache.dispose();
        let mut sorted = input.disposed_ids();
        sorted.sort();
        assert_eq!(sorted, vec!["ses_a", "ses_b"]);
    }

    #[test]
    fn suspends_a_detached_mobile_view_and_reuses_it_when_the_conversation_returns() {
        let input = Harness::setup(None);

        let first = input.cache.get();
        input.set_visible(false);
        assert!(!input.view("ses_a").is_active());
        input.set_visible(true);
        assert_eq!(input.cache.get(), first);
        assert!(input.view("ses_a").is_active());

        input.cache.dispose();
    }

    #[test]
    fn disposes_views_whose_location_scoped_providers_no_longer_match() {
        let input = Harness::setup(None);

        let first = input.cache.get();
        input.set_directory("/other");
        assert_ne!(input.cache.get(), first);
        assert_eq!(input.disposed_ids(), vec!["ses_a"]);
        input.set_directory("/repo");
        assert_ne!(input.cache.get(), first);
        assert_eq!(input.disposed_ids(), vec!["ses_a", "ses_a"]);

        input.cache.dispose();
        assert_eq!(input.disposed_ids().len(), 3);
    }

    #[test]
    fn disposes_views_on_workspace_changes_while_the_destination_is_not_rendered() {
        let input = Harness::setup(None);

        let first = input.cache.get();
        input.set_visible(false);
        input.set_directory("/other");
        assert_eq!(input.disposed_ids(), vec!["ses_a"]);
        input.set_directory("/repo");
        input.set_visible(true);
        assert_ne!(input.cache.get(), first);

        input.cache.dispose();
        assert_eq!(input.disposed_ids(), vec!["ses_a", "ses_a"]);
    }

    #[test]
    fn keeps_views_live_across_five_workspaces_for_both_update_orders() {
        for order in ["session-first", "workspace-first"] {
            let input = Harness::setup(None);
            let _initial = input.cache.get();
            let mut visited = vec!["ses_a".to_owned()];

            let sequence = [
                "ses_b", "ses_c", "ses_d", "ses_e", "ses_a", "ses_c", "ses_b", "ses_e", "ses_d",
                "ses_a",
            ];

            for (index, id) in sequence.iter().enumerate() {
                // Simulate batched update where cache.get() may run before or after sync_workspace().
                {
                    let mut guard = input.state.lock().unwrap();
                    if order == "workspace-first" {
                        guard.directory = format!("/repo/{id}");
                    }
                    guard.id = (*id).to_owned();
                    if order == "session-first" {
                        guard.directory = format!("/repo/{id}");
                    }
                }
                let selected = if order == "session-first" {
                    // Render runs before the workspace watcher in the same batch;
                    // the later sync_workspace() must keep this newly created view.
                    let view_id = input.cache.get();
                    input.cache.sync_workspace();
                    view_id
                } else {
                    input.cache.sync_workspace();
                    input.cache.get()
                };

                assert_eq!(input.disposed_ids(), visited, "order={order}, step={index}");
                input.set_messages(
                    id,
                    vec![user_msg(
                        &format!("msg_live_{index}"),
                        "Live update",
                        (index + 3) as i64,
                    )],
                );
                let view = input.view(id);
                assert_eq!(view.instance_id, selected);
                assert_eq!(view.data_messages(), format!("msg_live_{index}"));
                assert!(view.is_active());
                visited.push((*id).to_owned());
            }

            input.cache.dispose();
        }
    }

    #[test]
    fn evicts_the_least_recently_selected_view_and_disposes_all_retained_owners() {
        let input = Harness::setup(None);

        let first = input.cache.get();
        for index in 0..15 {
            input.set_id(&format!("ses_{index}"));
            input.cache.get();
        }
        input.set_id("ses_a");
        assert_eq!(input.cache.get(), first);
        input.set_id("ses_last");
        input.cache.get();
        assert_eq!(input.disposed_ids(), vec!["ses_0"]);
        input.set_id("ses_0");
        input.cache.get();
        assert_eq!(input.disposed_ids(), vec!["ses_0", "ses_1"]);

        input.cache.dispose();
        assert_eq!(input.disposed_ids().len(), 18);
    }

    #[test]
    fn prunes_detached_sessions_whose_tabs_are_closed_while_keeping_open_and_current() {
        let server_key = ServerKey::make("local");
        let tabs_ready = Arc::new(Mutex::new(false));
        let tabs_store = Arc::new(Mutex::new(vec![Tab::Session(SessionTab {
            server: server_key.clone(),
            session_id: "ses_b".to_owned(),
            route_session_id: Some("ses_child".to_owned()),
            route_parent_id: Some("ses_b".to_owned()),
        })]));

        let ready_reader = Arc::clone(&tabs_ready);
        let store_reader = Arc::clone(&tabs_store);
        let input = Harness::setup(Some(TimelineCacheTabsContext {
            server_key: server_key.clone(),
            tabs_ready: Arc::new(move || *ready_reader.lock().unwrap()),
            tabs_store: Arc::new(move || store_reader.lock().unwrap().clone()),
            session_root: Arc::new(|id| {
                if id == "ses_child" {
                    "ses_b".to_owned()
                } else {
                    id.to_owned()
                }
            }),
        }));

        input.cache.get(); // ses_a
        input.set_id("ses_b");
        input.cache.get(); // ses_b
        input.set_id("ses_c");
        input.cache.get(); // ses_c (current)

        // While tabs are not ready, nothing is pruned.
        input.cache.sync_open_tabs();
        assert!(input.disposed_ids().is_empty());

        // Once tabs are ready: ses_b is open, ses_c is current, ses_a is detached & closed -> pruned.
        *tabs_ready.lock().unwrap() = true;
        input.cache.sync_open_tabs();
        assert_eq!(input.disposed_ids(), vec!["ses_a"]);

        // Closing ses_b's tab prunes ses_b while keeping current ses_c.
        tabs_store.lock().unwrap().clear();
        input.cache.sync_open_tabs();
        assert_eq!(input.disposed_ids(), vec!["ses_a", "ses_b"]);

        input.cache.dispose();
        assert_eq!(input.disposed_ids(), vec!["ses_a", "ses_b", "ses_c"]);
    }
}
