//! 1:1 port of `packages/app/src/shell/notifications/notification.tsx`.

use crate::runtime::server::registry::ServerConnectionKey;
use crate::schema::session_error;
use crate::shell::notifications::coordinator::NotificationCoordinator;
use crate::shell::routes::session::session_href;
use crate::shell::tabs::tabs::{SessionTab, Tab, session_id_has_open_tab};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_NOTIFICATIONS: usize = 500;
const NOTIFICATION_TTL_MS: f64 = 1000.0 * 60.0 * 60.0 * 24.0 * 30.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Notification {
    TurnComplete {
        #[serde(skip_serializing_if = "Option::is_none")]
        directory: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        metadata: Option<Value>,
        time: f64,
        viewed: bool,
    },
    Error {
        #[serde(skip_serializing_if = "Option::is_none")]
        directory: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        metadata: Option<Value>,
        time: f64,
        viewed: bool,
        error: session_error::Error,
    },
}

impl Notification {
    pub fn directory(&self) -> Option<&str> {
        match self {
            Self::TurnComplete { directory, .. } | Self::Error { directory, .. } => {
                directory.as_deref()
            }
        }
    }

    pub fn session(&self) -> Option<&str> {
        match self {
            Self::TurnComplete { session, .. } | Self::Error { session, .. } => session.as_deref(),
        }
    }

    pub fn time(&self) -> f64 {
        match self {
            Self::TurnComplete { time, .. } | Self::Error { time, .. } => *time,
        }
    }

    pub fn viewed(&self) -> bool {
        match self {
            Self::TurnComplete { viewed, .. } | Self::Error { viewed, .. } => *viewed,
        }
    }

    pub fn set_viewed(&mut self, value: bool) {
        match self {
            Self::TurnComplete { viewed, .. } | Self::Error { viewed, .. } => *viewed = value,
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self, Self::Error { .. })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NotificationStore {
    pub list: Vec<Notification>,
}

#[derive(Clone, Debug, Default)]
struct ScopeIndex {
    all: HashMap<String, Vec<Notification>>,
    unseen: HashMap<String, Vec<Notification>>,
    unseen_count: HashMap<String, usize>,
    unseen_has_error: HashMap<String, bool>,
}

#[derive(Clone, Debug, Default)]
struct NotificationIndex {
    session: ScopeIndex,
    project: ScopeIndex,
}

pub trait NotificationTabs {
    fn add_session_tab(&mut self, server: ServerConnectionKey, session_id: String) -> Tab;
    fn remember_session_route(&mut self, tab: &SessionTab, session_id: &str);
    fn select(&mut self, tab: Tab);
}

pub fn open_notification_session<T: NotificationTabs + ?Sized>(
    tabs: &mut T,
    server: ServerConnectionKey,
    session_id: &str,
) {
    let tab = tabs.add_session_tab(server, session_id.to_string());
    let Tab::Session(ref session_tab) = tab else {
        return;
    };
    tabs.remember_session_route(session_tab, session_id);
    tabs.select(tab);
}

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

fn prune_notifications(list: Vec<Notification>, now: f64) -> Vec<Notification> {
    let cutoff = now - NOTIFICATION_TTL_MS;
    let mut pruned: Vec<Notification> = list
        .into_iter()
        .filter(|n| n.time() >= cutoff)
        .collect();
    if pruned.len() > MAX_NOTIFICATIONS {
        let drop = pruned.len() - MAX_NOTIFICATIONS;
        pruned.drain(0..drop);
    }
    pruned
}

fn build_notification_index(list: &[Notification]) -> NotificationIndex {
    let mut index = NotificationIndex::default();

    for notification in list {
        if let Some(session) = notification.session() {
            index
                .session
                .all
                .entry(session.to_string())
                .or_default()
                .push(notification.clone());
            if !notification.viewed() {
                let unseen = index
                    .session
                    .unseen
                    .entry(session.to_string())
                    .or_default();
                unseen.push(notification.clone());
                index
                    .session
                    .unseen_count
                    .insert(session.to_string(), unseen.len());
                if notification.is_error() {
                    index
                        .session
                        .unseen_has_error
                        .insert(session.to_string(), true);
                }
            }
        }

        if let Some(directory) = notification.directory() {
            index
                .project
                .all
                .entry(directory.to_string())
                .or_default()
                .push(notification.clone());
            if !notification.viewed() {
                let unseen = index
                    .project
                    .unseen
                    .entry(directory.to_string())
                    .or_default();
                unseen.push(notification.clone());
                index
                    .project
                    .unseen_count
                    .insert(directory.to_string(), unseen.len());
                if notification.is_error() {
                    index
                        .project
                        .unseen_has_error
                        .insert(directory.to_string(), true);
                }
            }
        }
    }

    index
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotificationSessionInfo {
    pub id: String,
    pub title: Option<String>,
    pub directory: String,
    pub parent_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerNotificationEvent {
    SessionSettled {
        id: String,
        session_id: String,
    },
    SessionExecutionFailed {
        id: String,
        session_id: String,
        error: session_error::Error,
    },
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NotificationSettings {
    pub sound_agent_enabled: bool,
    pub sound_errors_enabled: bool,
    pub notify_agent: bool,
    pub notify_errors: bool,
}

pub type NotifyFuture = Pin<Box<dyn Future<Output = ()> + Send>>;
pub type NotifyFn = Box<dyn Fn(String, String) -> NotifyFuture + Send + Sync>;
pub type PlaySoundFn = Box<dyn Fn(String) -> NotifyFuture + Send + Sync>;
pub type SessionLookupFn =
    Box<dyn Fn(&str) -> Option<NotificationSessionInfo> + Send + Sync>;
pub type OpenTabsFn = Box<dyn Fn() -> Vec<Tab> + Send + Sync>;
pub type CurrentPathFn = Box<dyn Fn() -> Option<String> + Send + Sync>;
pub type TranslateFn = Box<dyn Fn(&str) -> String + Send + Sync>;

pub struct ServerNotificationInput {
    pub key: ServerConnectionKey,
    pub coordinator: NotificationCoordinator,
    pub settings: NotificationSettings,
    pub lookup_session: SessionLookupFn,
    pub open_tabs: OpenTabsFn,
    pub current_pathname: CurrentPathFn,
    pub translate: TranslateFn,
    pub notify: NotifyFn,
    pub play_sound: PlaySoundFn,
    pub agent_sound_id: Option<String>,
    pub error_sound_id: Option<String>,
}

struct NotificationStateInner {
    store: NotificationStore,
    index: NotificationIndex,
    disposed: bool,
    ready: bool,
}

pub struct ServerNotificationState {
    input: ServerNotificationInput,
    inner: Arc<Mutex<NotificationStateInner>>,
}

impl ServerNotificationState {
    pub fn ready(&self) -> bool {
        self.inner.lock().unwrap().ready
    }

    pub fn dispose(&self) {
        self.inner.lock().unwrap().disposed = true;
    }

    fn append(&self, notification: Notification, now: f64) {
        let mut inner = self.inner.lock().unwrap();
        inner.store.list.push(notification);
        let list = std::mem::take(&mut inner.store.list);
        inner.store.list = prune_notifications(list, now);
        inner.index = build_notification_index(&inner.store.list);
    }

    fn viewed_in_current_session(&self, session_id: &str) -> bool {
        let href = session_href(&self.input.key, session_id);
        (self.input.current_pathname)().as_deref() == Some(href.as_str())
    }

    pub async fn handle_event(&self, event: ServerNotificationEvent) {
        let time = now_ms();
        match event {
            ServerNotificationEvent::SessionSettled { id, session_id } => {
                if self.inner.lock().unwrap().disposed {
                    return;
                }
                let Some(session) = (self.input.lookup_session)(&session_id) else {
                    return;
                };
                if session.parent_id.is_some() {
                    return;
                }
                let tabs = (self.input.open_tabs)();
                let has_open_tab = session_id_has_open_tab(&tabs, &self.input.key, &session_id);
                let dedup_id = format!("{}\0{id}", self.input.key.as_str());

                if has_open_tab
                    && self.input.settings.sound_agent_enabled
                    && let Some(ref sound_id) = self.input.agent_sound_id
                {
                    let sound_id = sound_id.clone();
                    self.input
                        .coordinator
                        .sound(&dedup_id, || (self.input.play_sound)(sound_id))
                        .await;
                }

                self.append(
                    Notification::TurnComplete {
                        directory: Some(session.directory),
                        time,
                        viewed: self.viewed_in_current_session(&session_id),
                        session: Some(session_id.clone()),
                        metadata: None,
                    },
                    time,
                );

                if has_open_tab && self.input.settings.notify_agent {
                    let title = (self.input.translate)("notification.session.responseReady.title");
                    let description = session.title.unwrap_or(session_id);
                    self.input
                        .coordinator
                        .system(&dedup_id, || (self.input.notify)(title, description))
                        .await;
                }
            }
            ServerNotificationEvent::SessionExecutionFailed {
                id,
                session_id,
                error,
            } => {
                if self.inner.lock().unwrap().disposed {
                    return;
                }
                let session = (self.input.lookup_session)(&session_id);
                if session.as_ref().and_then(|s| s.parent_id.as_ref()).is_some() {
                    return;
                }
                let tabs = (self.input.open_tabs)();
                let has_open_tab = session_id_has_open_tab(&tabs, &self.input.key, &session_id);
                let dedup_id = format!("{}\0{id}", self.input.key.as_str());

                if has_open_tab
                    && self.input.settings.sound_errors_enabled
                    && let Some(ref sound_id) = self.input.error_sound_id
                {
                    let sound_id = sound_id.clone();
                    self.input
                        .coordinator
                        .sound(&dedup_id, || (self.input.play_sound)(sound_id))
                        .await;
                }

                let directory = session.as_ref().map(|s| s.directory.clone());
                let description = session
                    .and_then(|s| s.title)
                    .unwrap_or_else(|| {
                        (self.input.translate)("notification.session.error.fallbackDescription")
                    });

                self.append(
                    Notification::Error {
                        directory,
                        time,
                        viewed: self.viewed_in_current_session(&session_id),
                        session: Some(session_id),
                        metadata: None,
                        error,
                    },
                    time,
                );

                if has_open_tab && self.input.settings.notify_errors {
                    let title = (self.input.translate)("notification.session.error.title");
                    self.input
                        .coordinator
                        .system(&dedup_id, || (self.input.notify)(title, description))
                        .await;
                }
            }
            ServerNotificationEvent::Other => {}
        }
    }

    pub fn session_all(&self, session: &str) -> Vec<Notification> {
        self.inner
            .lock()
            .unwrap()
            .index
            .session
            .all
            .get(session)
            .cloned()
            .unwrap_or_default()
    }

    pub fn session_unseen(&self, session: &str) -> Vec<Notification> {
        self.inner
            .lock()
            .unwrap()
            .index
            .session
            .unseen
            .get(session)
            .cloned()
            .unwrap_or_default()
    }

    pub fn session_unseen_count(&self, session: &str) -> usize {
        self.inner
            .lock()
            .unwrap()
            .index
            .session
            .unseen_count
            .get(session)
            .copied()
            .unwrap_or(0)
    }

    pub fn session_unseen_has_error(&self, session: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .index
            .session
            .unseen_has_error
            .get(session)
            .copied()
            .unwrap_or(false)
    }

    pub fn session_mark_viewed(&self, session: &str) {
        let mut inner = self.inner.lock().unwrap();
        let has_unseen = inner
            .index
            .session
            .unseen
            .get(session)
            .is_some_and(|v| !v.is_empty());
        if !has_unseen {
            return;
        }
        let mut changed = false;
        for notification in &mut inner.store.list {
            if notification.session() == Some(session) && !notification.viewed() {
                notification.set_viewed(true);
                changed = true;
            }
        }
        if changed {
            inner.index = build_notification_index(&inner.store.list);
        }
    }

    pub fn project_all(&self, directory: &str) -> Vec<Notification> {
        self.inner
            .lock()
            .unwrap()
            .index
            .project
            .all
            .get(directory)
            .cloned()
            .unwrap_or_default()
    }

    pub fn project_unseen(&self, directory: &str) -> Vec<Notification> {
        self.inner
            .lock()
            .unwrap()
            .index
            .project
            .unseen
            .get(directory)
            .cloned()
            .unwrap_or_default()
    }

    pub fn project_unseen_count(&self, directory: &str) -> usize {
        self.inner
            .lock()
            .unwrap()
            .index
            .project
            .unseen_count
            .get(directory)
            .copied()
            .unwrap_or(0)
    }

    pub fn project_unseen_has_error(&self, directory: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .index
            .project
            .unseen_has_error
            .get(directory)
            .copied()
            .unwrap_or(false)
    }

    pub fn project_mark_viewed(&self, directory: &str) {
        let mut inner = self.inner.lock().unwrap();
        let sessions: HashSet<String> = inner
            .index
            .project
            .unseen
            .get(directory)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|n| n.session().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if inner
            .index
            .project
            .unseen
            .get(directory)
            .is_none_or(Vec::is_empty)
        {
            return;
        }
        let _ = sessions;
        for notification in &mut inner.store.list {
            if notification.directory() == Some(directory) && !notification.viewed() {
                notification.set_viewed(true);
            }
        }
        inner.index = build_notification_index(&inner.store.list);
    }
}

pub fn create_server_notification_state(
    input: ServerNotificationInput,
) -> ServerNotificationState {
    ServerNotificationState {
        input,
        inner: Arc::new(Mutex::new(NotificationStateInner {
            store: NotificationStore::default(),
            index: NotificationIndex::default(),
            disposed: false,
            ready: false,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::notifications::coordinator::create_notification_coordinator;

    struct MockTabs {
        calls: Vec<String>,
        server: ServerConnectionKey,
    }

    impl NotificationTabs for MockTabs {
        fn add_session_tab(&mut self, _server: ServerConnectionKey, session_id: String) -> Tab {
            self.calls.push(format!("add:{session_id}"));
            Tab::Session(SessionTab {
                server: self.server.clone(),
                session_id,
                route_session_id: None,
                route_parent_id: None,
            })
        }

        fn remember_session_route(&mut self, _tab: &SessionTab, session_id: &str) {
            self.calls.push(format!("route:{session_id}"));
        }

        fn select(&mut self, tab: Tab) {
            let label = match tab {
                Tab::Session(s) => s.session_id,
                Tab::Draft(d) => d.draft_id,
            };
            self.calls.push(format!("select:{label}"));
        }
    }

    #[test]
    fn opens_notification_sessions_through_the_tab_router() {
        let server = ServerConnectionKey::make("local\nhttp://localhost:4096");
        let mut tabs = MockTabs {
            calls: Vec::new(),
            server: server.clone(),
        };

        open_notification_session(&mut tabs, server, "session-1");
        assert_eq!(
            tabs.calls,
            vec!["add:session-1", "route:session-1", "select:session-1"]
        );
    }

    #[tokio::test]
    async fn system_alert_for_settled_and_failed_requires_an_open_session_tab() {
        let server = ServerConnectionKey::make("local\nhttp://localhost:4096");
        let session = NotificationSessionInfo {
            id: "session-1".to_string(),
            title: Some("Test session".to_string()),
            directory: "/project".to_string(),
            parent_id: None,
        };

        let cases = [
            (false, "notification.session.responseReady.title"),
            (true, "notification.session.error.title"),
        ];

        for (is_error, expected_title) in cases {
            let alerts = Arc::new(Mutex::new(Vec::<String>::new()));
            let tabs = Arc::new(Mutex::new(vec![Tab::Session(SessionTab {
                server: server.clone(),
                session_id: "another-session".to_string(),
                route_session_id: None,
                route_parent_id: None,
            })]));

            let alerts_cb = Arc::clone(&alerts);
            let tabs_cb = Arc::clone(&tabs);
            let session_clone = session.clone();

            let state = create_server_notification_state(ServerNotificationInput {
                key: server.clone(),
                coordinator: create_notification_coordinator(),
                settings: NotificationSettings {
                    sound_agent_enabled: false,
                    sound_errors_enabled: false,
                    notify_agent: true,
                    notify_errors: true,
                },
                lookup_session: Box::new(move |_| Some(session_clone.clone())),
                open_tabs: Box::new(move || tabs_cb.lock().unwrap().clone()),
                current_pathname: Box::new(|| None),
                translate: Box::new(|key| key.to_string()),
                notify: Box::new(move |title, _desc| {
                    let alerts_cb = Arc::clone(&alerts_cb);
                    Box::pin(async move {
                        alerts_cb.lock().unwrap().push(title);
                    })
                }),
                play_sound: Box::new(|_| Box::pin(async {})),
                agent_sound_id: None,
                error_sound_id: None,
            });

            state.handle_event(ServerNotificationEvent::Other).await;
            assert!(state.session_all("session-1").is_empty());
            assert!(alerts.lock().unwrap().is_empty());

            let make_event = |id: &str| {
                if is_error {
                    ServerNotificationEvent::SessionExecutionFailed {
                        id: id.to_string(),
                        session_id: "session-1".to_string(),
                        error: session_error::Error {
                            r#type: "api".to_string(),
                            message: "failed".to_string(),
                            status: Some(500),
                            response: None,
                            provider: None,
                            model: None,
                            url: None,
                        },
                    }
                } else {
                    ServerNotificationEvent::SessionSettled {
                        id: id.to_string(),
                        session_id: "session-1".to_string(),
                    }
                }
            };

            state.handle_event(make_event("event-1")).await;
            assert_eq!(state.session_all("session-1").len(), 1);
            assert!(alerts.lock().unwrap().is_empty());

            *tabs.lock().unwrap() = vec![Tab::Session(SessionTab {
                server: server.clone(),
                session_id: "session-1".to_string(),
                route_session_id: None,
                route_parent_id: None,
            })];
            state.handle_event(make_event("event-2")).await;
            assert_eq!(*alerts.lock().unwrap(), vec![expected_title]);
            state.dispose();
        }
    }
}
