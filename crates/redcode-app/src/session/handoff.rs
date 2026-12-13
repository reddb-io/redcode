//! 1:1 port of `packages/app/src/session/handoff.ts`.
//!
//! Keeps optimistic prompts visible until their admission echo, recovering a missed
//! echo with a bounded invalidation + sync pass driven by `handoff_machine`.

use crate::runtime::server::client::{
    OpenCodeEvent, OpenCodeEventSource, ServerConnectionStatus, UnsubscribeFn,
};
use crate::schema::session_message;
use crate::session::handoff_machine::{
    HandoffTimer, SessionHandoffEffect, SessionHandoffEvent, SessionHandoffState,
    create_session_handoff_state, select_session_handoff, select_session_handoff_held,
    transition_session_handoff,
};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

pub use crate::session::handoff_machine::SessionMessageHandoff;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ConnectionStatusAccessor = Arc<dyn Fn() -> ServerConnectionStatus + Send + Sync>;

/// Server data store slice consumed by [`create_session_message_handoffs`].
pub trait SessionHandoffData: Send + Sync {
    fn invalidate(&self, session_id: &str);
    fn pending_invalidate(&self, session_id: &str);
    fn message_invalidate(&self, session_id: &str);
    fn sync(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn pending_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
    fn message_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>>;
}

/// Input dependencies for [`create_session_message_handoffs`].
pub struct SessionMessageHandoffsInput {
    pub connection_status: ConnectionStatusAccessor,
    pub event: OpenCodeEventSource,
    pub data: Arc<dyn SessionHandoffData>,
    /// Optional timeout delay override (ms) for deterministic fast tests.
    pub delay_override_ms: Option<u64>,
}

struct TimerEntry {
    token: u64,
    handle: JoinHandle<()>,
}

struct HandoffRuntime {
    state: Mutex<SessionHandoffState>,
    timers: Mutex<HashMap<String, TimerEntry>>,
    next_timer_token: AtomicU64,
    connection_status: ConnectionStatusAccessor,
    data: Arc<dyn SessionHandoffData>,
    delay_override_ms: Option<u64>,
    unsubscribes: Mutex<Vec<UnsubscribeFn>>,
}

impl HandoffRuntime {
    fn dispatch(self: &Arc<Self>, event: SessionHandoffEvent) {
        let effects = {
            let mut guard = self.state.lock().unwrap();
            let previous = guard.clone();
            let result = transition_session_handoff(previous, event);
            if result.state != *guard {
                *guard = result.state;
            }
            result.effects
        };
        for effect in effects {
            self.run_effect(effect);
        }
    }

    fn run_effect(self: &Arc<Self>, effect: SessionHandoffEffect) {
        match effect {
            SessionHandoffEffect::TimerCancelAll => {
                let pending = std::mem::take(&mut *self.timers.lock().unwrap());
                for (_, entry) in pending {
                    entry.handle.abort();
                }
            }
            SessionHandoffEffect::TimerCancel { session_id } => {
                if let Some(entry) = self.timers.lock().unwrap().remove(&session_id) {
                    entry.handle.abort();
                }
            }
            SessionHandoffEffect::Sync {
                session_id,
                attempt,
            } => {
                self.data.invalidate(&session_id);
                self.data.pending_invalidate(&session_id);
                self.data.message_invalidate(&session_id);

                let runtime = Arc::clone(self);
                let data = Arc::clone(&self.data);
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    handle.spawn(async move {
                        let _ = tokio::join!(
                            data.sync(&session_id),
                            data.pending_sync(&session_id),
                            data.message_sync(&session_id),
                        );
                        runtime.dispatch(SessionHandoffEvent::SyncSettled {
                            session_id,
                            attempt,
                        });
                    });
                }
            }
            SessionHandoffEffect::TimerSet {
                session_id,
                timer,
                attempt,
                delay_ms,
            } => {
                if let Some(prev) = self.timers.lock().unwrap().remove(&session_id) {
                    prev.handle.abort();
                }
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    let token = self.next_timer_token.fetch_add(1, Ordering::SeqCst);
                    let runtime = Arc::clone(self);
                    let sid = session_id.clone();
                    let effective_delay = self.delay_override_ms.unwrap_or(delay_ms);
                    let task = handle.spawn(async move {
                        tokio::time::sleep(Duration::from_millis(effective_delay)).await;
                        {
                            let mut map = runtime.timers.lock().unwrap();
                            if map.get(&sid).is_some_and(|e| e.token == token) {
                                map.remove(&sid);
                            }
                        }
                        let timeout_event = match timer {
                            HandoffTimer::Sending => SessionHandoffEvent::SendingTimedOut {
                                session_id: sid,
                                attempt,
                            },
                            HandoffTimer::Echo => SessionHandoffEvent::EchoTimedOut {
                                session_id: sid,
                                attempt,
                            },
                            HandoffTimer::Sync => SessionHandoffEvent::SyncTimedOut {
                                session_id: sid,
                                attempt,
                            },
                        };
                        runtime.dispatch(timeout_event);
                    });
                    self.timers
                        .lock()
                        .unwrap()
                        .insert(session_id, TimerEntry { token, handle: task });
                }
            }
        }
    }
}

/// Per-session handoff mutator returned by [`SessionMessageHandoffs::for_session`].
#[derive(Clone)]
pub struct SessionHandoffHandle {
    session_id: String,
    runtime: Arc<HandoffRuntime>,
}

impl SessionHandoffHandle {
    pub fn set(&self, message: session_message::User) {
        self.runtime.dispatch(SessionHandoffEvent::HandoffSet {
            session_id: self.session_id.clone(),
            handoff: SessionMessageHandoff { message },
        });
    }

    pub fn hold(&self, message: session_message::User) {
        self.runtime.dispatch(SessionHandoffEvent::HandoffHeld {
            session_id: self.session_id.clone(),
            handoff: SessionMessageHandoff { message },
        });
    }

    pub fn settle(&self, message_id: impl Into<String>) {
        self.runtime.dispatch(SessionHandoffEvent::PromptSettled {
            session_id: self.session_id.clone(),
            message_id: message_id.into(),
        });
    }

    pub fn clear(&self, message_id: impl Into<String>) {
        self.runtime.dispatch(SessionHandoffEvent::HandoffCleared {
            session_id: self.session_id.clone(),
            message_id: message_id.into(),
        });
    }
}

/// Controller returned by [`create_session_message_handoffs`].
#[derive(Clone)]
pub struct SessionMessageHandoffs {
    runtime: Arc<HandoffRuntime>,
}

impl SessionMessageHandoffs {
    pub fn get(&self, session_id: Option<&str>) -> Option<SessionMessageHandoff> {
        let guard = self.runtime.state.lock().unwrap();
        select_session_handoff(&guard, session_id).cloned()
    }

    pub fn held(&self, session_id: &str, message_id: &str) -> bool {
        let guard = self.runtime.state.lock().unwrap();
        select_session_handoff_held(&guard, session_id, message_id)
    }

    pub fn for_session(&self, session_id: impl Into<String>) -> SessionHandoffHandle {
        SessionHandoffHandle {
            session_id: session_id.into(),
            runtime: Arc::clone(&self.runtime),
        }
    }

    /// Reads the connection status accessor and dispatches `connection.changed` when needed.
    pub fn sync_connection(&self) {
        let connected = (self.runtime.connection_status)() == ServerConnectionStatus::Connected;
        self.set_connected(connected);
    }

    /// Explicitly notifies the handoff state machine of a connection status change.
    pub fn set_connected(&self, connected: bool) {
        self.runtime
            .dispatch(SessionHandoffEvent::ConnectionChanged { connected });
    }

    /// Unsubscribes all event listeners and transitions the state machine to `Disposed`,
    /// cancelling all pending timers (`onCleanup`).
    pub fn dispose(&self) {
        let stops = std::mem::take(&mut *self.runtime.unsubscribes.lock().unwrap());
        for stop in stops {
            stop();
        }
        self.runtime.dispatch(SessionHandoffEvent::Disposed);
    }
}

fn cleared_from_event(event: &Arc<OpenCodeEvent>) -> Option<SessionHandoffEvent> {
    let session_id = event.data.get("sessionID")?.as_str()?.to_owned();
    let message_id = event.data.get("inboxID")?.as_str()?.to_owned();
    Some(SessionHandoffEvent::HandoffCleared {
        session_id,
        message_id,
    })
}

/// Creates a live session message handoff controller wired to server events, connection state,
/// and bounded timeout/sync recovery (`createSessionMessageHandoffs`).
pub fn create_session_message_handoffs(
    input: SessionMessageHandoffsInput,
) -> SessionMessageHandoffs {
    let initial_connected = (input.connection_status)() == ServerConnectionStatus::Connected;
    let runtime = Arc::new(HandoffRuntime {
        state: Mutex::new(create_session_handoff_state(initial_connected)),
        timers: Mutex::new(HashMap::new()),
        next_timer_token: AtomicU64::new(1),
        connection_status: input.connection_status,
        data: input.data,
        delay_override_ms: input.delay_override_ms,
        unsubscribes: Mutex::new(Vec::new()),
    });

    let mut stops = Vec::with_capacity(5);

    for event_type in [
        "session.inbox.enqueued",
        "session.inbox.delivered",
        "session.inbox.cancelled",
    ] {
        let rt = Arc::clone(&runtime);
        stops.push(input.event.on(event_type, move |event| {
            if let Some(ev) = cleared_from_event(event) {
                rt.dispatch(ev);
            }
        }));
    }

    {
        let rt = Arc::clone(&runtime);
        stops.push(
            input
                .event
                .on("session.inbox.delivery.changed", move |event| {
                    if event.data.get("delivery").and_then(|v| v.as_str()) == Some("queue")
                        && let Some(ev) = cleared_from_event(event)
                    {
                        rt.dispatch(ev);
                    }
                }),
        );
    }

    {
        let rt = Arc::clone(&runtime);
        stops.push(input.event.on("session.deleted", move |event| {
            if let Some(session_id) = event.data.get("sessionID").and_then(|v| v.as_str()) {
                rt.dispatch(SessionHandoffEvent::SessionDeleted {
                    session_id: session_id.to_owned(),
                });
            }
        }));
    }

    *runtime.unsubscribes.lock().unwrap() = stops;
    SessionMessageHandoffs { runtime }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::client::create_open_code_event_source;
    use crate::schema::schema::DateTimeUtcFromMillis;
    use serde_json::json;

    fn user_message(id: &str) -> session_message::User {
        session_message::User {
            id: session_message::ID::make(id),
            metadata: None,
            time: session_message::CreatedTime {
                created: DateTimeUtcFromMillis(1),
            },
            text: id.to_owned(),
            files: None,
            agents: None,
            skills: None,
        }
    }

    #[derive(Default)]
    struct StubHandoffData {
        calls: Mutex<Vec<String>>,
        fail_sync: bool,
    }

    impl SessionHandoffData for StubHandoffData {
        fn invalidate(&self, session_id: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("invalidate:{session_id}"));
        }

        fn pending_invalidate(&self, session_id: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("pending.invalidate:{session_id}"));
        }

        fn message_invalidate(&self, session_id: &str) {
            self.calls
                .lock()
                .unwrap()
                .push(format!("message.invalidate:{session_id}"));
        }

        fn sync(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.calls.lock().unwrap().push(format!("sync:{session_id}"));
            let fail = self.fail_sync;
            Box::pin(async move {
                if fail {
                    Err("sync failed".to_owned())
                } else {
                    Ok(())
                }
            })
        }

        fn pending_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("pending.sync:{session_id}"));
            Box::pin(async { Ok(()) })
        }

        fn message_sync(&self, session_id: &str) -> BoxFuture<Result<(), String>> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("message.sync:{session_id}"));
            Box::pin(async { Ok(()) })
        }
    }

    fn event(kind: &str, data: serde_json::Value) -> Arc<OpenCodeEvent> {
        Arc::new(OpenCodeEvent {
            id: "evt_1".to_owned(),
            created: None,
            r#type: kind.to_owned(),
            location: None,
            data,
        })
    }

    #[tokio::test]
    async fn clears_handoffs_from_inbox_and_session_deleted_events() {
        let bus = create_open_code_event_source();
        let data = Arc::new(StubHandoffData::default());
        let handoffs = create_session_message_handoffs(SessionMessageHandoffsInput {
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            event: bus.event.clone(),
            data,
            delay_override_ms: None,
        });

        let ses = handoffs.for_session("ses_1");
        ses.hold(user_message("msg_1"));
        assert!(handoffs.held("ses_1", "msg_1"));
        assert_eq!(
            handoffs.get(Some("ses_1")).unwrap().message.id.as_str(),
            "msg_1"
        );

        // delivery === "steer" should NOT clear the handoff.
        bus.publish(event(
            "session.inbox.delivery.changed",
            json!({ "sessionID": "ses_1", "inboxID": "msg_1", "delivery": "steer" }),
        ));
        assert!(handoffs.get(Some("ses_1")).is_some());

        // delivery === "queue" clears the matching handoff.
        bus.publish(event(
            "session.inbox.delivery.changed",
            json!({ "sessionID": "ses_1", "inboxID": "msg_1", "delivery": "queue" }),
        ));
        assert!(handoffs.get(Some("ses_1")).is_none());

        // enqueued / delivered / cancelled clear matching handoff.
        for kind in [
            "session.inbox.enqueued",
            "session.inbox.delivered",
            "session.inbox.cancelled",
        ] {
            ses.set(user_message("msg_2"));
            assert!(handoffs.get(Some("ses_1")).is_some());
            bus.publish(event(
                kind,
                json!({ "sessionID": "ses_1", "inboxID": "msg_2" }),
            ));
            assert!(handoffs.get(Some("ses_1")).is_none(), "event={kind}");
        }

        // session.deleted clears session handoff regardless of message ID.
        ses.set(user_message("msg_3"));
        bus.publish(event("session.deleted", json!({ "sessionID": "ses_1" })));
        assert!(handoffs.get(Some("ses_1")).is_none());

        handoffs.dispose();
    }

    #[tokio::test(start_paused = true)]
    async fn recovers_missed_echo_with_invalidation_and_sync_and_clears_even_on_sync_error() {
        let bus = create_open_code_event_source();
        let data = Arc::new(StubHandoffData {
            calls: Mutex::new(Vec::new()),
            fail_sync: true,
        });
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Connected));
        let status_reader = Arc::clone(&status);

        let handoffs = create_session_message_handoffs(SessionMessageHandoffsInput {
            connection_status: Arc::new(move || *status_reader.lock().unwrap()),
            event: bus.event.clone(),
            data: Arc::clone(&data) as Arc<dyn SessionHandoffData>,
            delay_override_ms: Some(15),
        });

        let ses = handoffs.for_session("ses_1");
        ses.set(user_message("msg_1"));
        ses.settle("msg_1");
        assert!(handoffs.get(Some("ses_1")).is_some());

        tokio::time::sleep(Duration::from_millis(60)).await;

        assert!(handoffs.get(Some("ses_1")).is_none());
        let calls = data.calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                "invalidate:ses_1",
                "pending.invalidate:ses_1",
                "message.invalidate:ses_1",
                "sync:ses_1",
                "pending.sync:ses_1",
                "message.sync:ses_1",
            ]
        );

        handoffs.dispose();
    }

    #[tokio::test(start_paused = true)]
    async fn syncs_immediately_when_reconnecting_after_disconnected_settle() {
        let bus = create_open_code_event_source();
        let data = Arc::new(StubHandoffData::default());
        let status = Arc::new(Mutex::new(ServerConnectionStatus::Disconnected));
        let status_reader = Arc::clone(&status);

        let handoffs = create_session_message_handoffs(SessionMessageHandoffsInput {
            connection_status: Arc::new(move || *status_reader.lock().unwrap()),
            event: bus.event.clone(),
            data: Arc::clone(&data) as Arc<dyn SessionHandoffData>,
            delay_override_ms: Some(500),
        });

        let ses = handoffs.for_session("ses_2");
        ses.set(user_message("msg_10"));
        ses.settle("msg_10");
        assert!(data.calls.lock().unwrap().is_empty());

        *status.lock().unwrap() = ServerConnectionStatus::Connected;
        handoffs.sync_connection();
        tokio::time::sleep(Duration::from_millis(20)).await;

        assert!(handoffs.get(Some("ses_2")).is_none());
        assert!(
            data.calls
                .lock()
                .unwrap()
                .contains(&"sync:ses_2".to_owned())
        );

        handoffs.dispose();
    }
}
