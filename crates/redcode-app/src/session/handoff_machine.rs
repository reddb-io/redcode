//! 1:1 port of `packages/app/src/session/handoff-machine.ts`.

use crate::schema::session_message;
use std::collections::BTreeMap;

pub const HANDOFF_ECHO_TIMEOUT_MS: u64 = 1_000;
pub const HANDOFF_SEND_TIMEOUT_MS: u64 = 30_000;
pub const HANDOFF_SYNC_TIMEOUT_MS: u64 = 10_000;

#[derive(Clone, Debug, PartialEq)]
pub struct SessionMessageHandoff {
    pub message: session_message::User,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandoffPhase {
    Held,
    Sending,
    AwaitingEcho,
    Syncing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HandoffEntry {
    pub phase: HandoffPhase,
    pub attempt: u64,
    pub handoff: SessionMessageHandoff,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SessionHandoffState {
    Active {
        connected: bool,
        issued: u64,
        entries: BTreeMap<String, HandoffEntry>,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SessionHandoffEvent {
    HandoffSet {
        session_id: String,
        handoff: SessionMessageHandoff,
    },
    HandoffHeld {
        session_id: String,
        handoff: SessionMessageHandoff,
    },
    PromptSettled {
        session_id: String,
        message_id: String,
    },
    HandoffCleared {
        session_id: String,
        message_id: String,
    },
    SessionDeleted {
        session_id: String,
    },
    ConnectionChanged {
        connected: bool,
    },
    SendingTimedOut {
        session_id: String,
        attempt: u64,
    },
    EchoTimedOut {
        session_id: String,
        attempt: u64,
    },
    SyncSettled {
        session_id: String,
        attempt: u64,
    },
    SyncTimedOut {
        session_id: String,
        attempt: u64,
    },
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandoffTimer {
    Sending,
    Echo,
    Sync,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionHandoffEffect {
    TimerSet {
        session_id: String,
        timer: HandoffTimer,
        attempt: u64,
        delay_ms: u64,
    },
    TimerCancel {
        session_id: String,
    },
    TimerCancelAll,
    Sync {
        session_id: String,
        attempt: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionHandoffTransition {
    pub state: SessionHandoffState,
    pub effects: Vec<SessionHandoffEffect>,
}

pub fn create_session_handoff_state(connected: bool) -> SessionHandoffState {
    SessionHandoffState::Active {
        connected,
        issued: 0,
        entries: BTreeMap::new(),
    }
}

pub fn select_session_handoff<'a>(
    state: &'a SessionHandoffState,
    session_id: Option<&str>,
) -> Option<&'a SessionMessageHandoff> {
    let sid = session_id?;
    match state {
        SessionHandoffState::Active { entries, .. } => entries.get(sid).map(|e| &e.handoff),
        SessionHandoffState::Disposed => None,
    }
}

pub fn select_session_handoff_held(
    state: &SessionHandoffState,
    session_id: &str,
    message_id: &str,
) -> bool {
    match state {
        SessionHandoffState::Active { entries, .. } => entries
            .get(session_id)
            .is_some_and(|e| e.phase == HandoffPhase::Held && e.handoff.message.id.as_str() == message_id),
        SessionHandoffState::Disposed => false,
    }
}

pub fn transition_session_handoff(
    state: SessionHandoffState,
    event: SessionHandoffEvent,
) -> SessionHandoffTransition {
    let SessionHandoffState::Active {
        connected,
        issued,
        mut entries,
    } = state
    else {
        return SessionHandoffTransition {
            state,
            effects: Vec::new(),
        };
    };

    match event {
        SessionHandoffEvent::Disposed => {
            let effects = if entries.is_empty() {
                Vec::new()
            } else {
                vec![SessionHandoffEffect::TimerCancelAll]
            };
            SessionHandoffTransition {
                state: SessionHandoffState::Disposed,
                effects,
            }
        }

        SessionHandoffEvent::ConnectionChanged {
            connected: next_connected,
        } => {
            if connected == next_connected {
                return SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                };
            }
            let mut effects = Vec::new();
            for (session_id, entry) in entries.iter_mut() {
                if entry.phase != HandoffPhase::AwaitingEcho {
                    continue;
                }
                if next_connected {
                    entry.phase = HandoffPhase::Syncing;
                    effects.push(SessionHandoffEffect::Sync {
                        session_id: session_id.clone(),
                        attempt: entry.attempt,
                    });
                    effects.push(SessionHandoffEffect::TimerSet {
                        session_id: session_id.clone(),
                        timer: HandoffTimer::Sync,
                        attempt: entry.attempt,
                        delay_ms: HANDOFF_SYNC_TIMEOUT_MS,
                    });
                } else {
                    effects.push(SessionHandoffEffect::TimerSet {
                        session_id: session_id.clone(),
                        timer: HandoffTimer::Echo,
                        attempt: entry.attempt,
                        delay_ms: HANDOFF_SEND_TIMEOUT_MS,
                    });
                }
            }
            SessionHandoffTransition {
                state: SessionHandoffState::Active {
                    connected: next_connected,
                    issued,
                    entries,
                },
                effects,
            }
        }

        SessionHandoffEvent::HandoffSet {
            session_id,
            handoff,
        } => {
            let attempt = issued + 1;
            entries.insert(
                session_id.clone(),
                HandoffEntry {
                    phase: HandoffPhase::Sending,
                    attempt,
                    handoff,
                },
            );
            SessionHandoffTransition {
                state: SessionHandoffState::Active {
                    connected,
                    issued: attempt,
                    entries,
                },
                effects: vec![SessionHandoffEffect::TimerSet {
                    session_id,
                    timer: HandoffTimer::Sending,
                    attempt,
                    delay_ms: HANDOFF_SEND_TIMEOUT_MS,
                }],
            }
        }

        SessionHandoffEvent::HandoffHeld {
            session_id,
            handoff,
        } => {
            let attempt = issued + 1;
            let had_existing = entries.contains_key(&session_id);
            entries.insert(
                session_id.clone(),
                HandoffEntry {
                    phase: HandoffPhase::Held,
                    attempt,
                    handoff,
                },
            );
            let effects = if had_existing {
                vec![SessionHandoffEffect::TimerCancel { session_id }]
            } else {
                Vec::new()
            };
            SessionHandoffTransition {
                state: SessionHandoffState::Active {
                    connected,
                    issued: attempt,
                    entries,
                },
                effects,
            }
        }

        SessionHandoffEvent::PromptSettled {
            session_id,
            message_id,
        } => {
            let should_advance = entries.get(&session_id).is_some_and(|e| {
                e.phase == HandoffPhase::Sending && e.handoff.message.id.as_str() == message_id
            });
            if !should_advance {
                return SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                };
            }
            let attempt = issued + 1;
            if let Some(entry) = entries.get_mut(&session_id) {
                entry.phase = HandoffPhase::AwaitingEcho;
                entry.attempt = attempt;
            }
            let delay_ms = if connected {
                HANDOFF_ECHO_TIMEOUT_MS
            } else {
                HANDOFF_SEND_TIMEOUT_MS
            };
            SessionHandoffTransition {
                state: SessionHandoffState::Active {
                    connected,
                    issued: attempt,
                    entries,
                },
                effects: vec![SessionHandoffEffect::TimerSet {
                    session_id,
                    timer: HandoffTimer::Echo,
                    attempt,
                    delay_ms,
                }],
            }
        }

        SessionHandoffEvent::HandoffCleared {
            session_id,
            message_id,
        } => {
            let matches = entries
                .get(&session_id)
                .is_some_and(|e| e.handoff.message.id.as_str() == message_id);
            if matches {
                entries.remove(&session_id);
                SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: vec![SessionHandoffEffect::TimerCancel { session_id }],
                }
            } else {
                SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                }
            }
        }

        SessionHandoffEvent::SessionDeleted { session_id } => {
            if entries.remove(&session_id).is_some() {
                SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: vec![SessionHandoffEffect::TimerCancel { session_id }],
                }
            } else {
                SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                }
            }
        }

        event @ (SessionHandoffEvent::SendingTimedOut { .. }
        | SessionHandoffEvent::EchoTimedOut { .. }) => {
            let (session_id, attempt, expected_phase) = match event {
                SessionHandoffEvent::SendingTimedOut {
                    session_id,
                    attempt,
                } => (session_id, attempt, HandoffPhase::Sending),
                SessionHandoffEvent::EchoTimedOut {
                    session_id,
                    attempt,
                } => (session_id, attempt, HandoffPhase::AwaitingEcho),
                _ => unreachable!(),
            };
            let matches = entries
                .get(&session_id)
                .is_some_and(|e| e.attempt == attempt && e.phase == expected_phase);
            if !matches {
                return SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                };
            }
            if !connected {
                entries.remove(&session_id);
                return SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                };
            }
            let next_attempt = issued + 1;
            if let Some(entry) = entries.get_mut(&session_id) {
                entry.phase = HandoffPhase::Syncing;
                entry.attempt = next_attempt;
            }
            SessionHandoffTransition {
                state: SessionHandoffState::Active {
                    connected,
                    issued: next_attempt,
                    entries,
                },
                effects: vec![
                    SessionHandoffEffect::Sync {
                        session_id: session_id.clone(),
                        attempt: next_attempt,
                    },
                    SessionHandoffEffect::TimerSet {
                        session_id,
                        timer: HandoffTimer::Sync,
                        attempt: next_attempt,
                        delay_ms: HANDOFF_SYNC_TIMEOUT_MS,
                    },
                ],
            }
        }

        SessionHandoffEvent::SyncSettled {
            session_id,
            attempt,
        } => {
            let matches = entries
                .get(&session_id)
                .is_some_and(|e| e.attempt == attempt && e.phase == HandoffPhase::Syncing);
            if matches {
                entries.remove(&session_id);
                SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: vec![SessionHandoffEffect::TimerCancel { session_id }],
                }
            } else {
                SessionHandoffTransition {
                    state: SessionHandoffState::Active {
                        connected,
                        issued,
                        entries,
                    },
                    effects: Vec::new(),
                }
            }
        }

        SessionHandoffEvent::SyncTimedOut {
            session_id,
            attempt,
        } => {
            let matches = entries
                .get(&session_id)
                .is_some_and(|e| e.attempt == attempt && e.phase == HandoffPhase::Syncing);
            if matches {
                entries.remove(&session_id);
            }
            SessionHandoffTransition {
                state: SessionHandoffState::Active {
                    connected,
                    issued,
                    entries,
                },
                effects: Vec::new(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::schema::DateTimeUtcFromMillis;

    fn handoff(id: &str) -> SessionMessageHandoff {
        SessionMessageHandoff {
            message: session_message::User {
                id: session_message::ID::make(id),
                metadata: None,
                time: session_message::CreatedTime {
                    created: DateTimeUtcFromMillis(1),
                },
                text: id.to_string(),
                files: None,
                agents: None,
                skills: None,
            },
        }
    }

    fn set(id: &str) -> SessionHandoffEvent {
        SessionHandoffEvent::HandoffSet {
            session_id: "ses_1".to_string(),
            handoff: handoff(id),
        }
    }

    fn replay(events: Vec<SessionHandoffEvent>) -> Vec<SessionHandoffTransition> {
        let mut steps = Vec::new();
        let mut current = create_session_handoff_state(true);
        for event in events {
            let next = transition_session_handoff(current, event);
            current = next.state.clone();
            steps.push(next);
        }
        steps
    }

    #[test]
    fn syncs_and_clears_a_settled_prompt_whose_echo_never_arrives() {
        let steps = replay(vec![
            set("msg_1"),
            SessionHandoffEvent::PromptSettled {
                session_id: "ses_1".to_string(),
                message_id: "msg_1".to_string(),
            },
            SessionHandoffEvent::EchoTimedOut {
                session_id: "ses_1".to_string(),
                attempt: 2,
            },
            SessionHandoffEvent::SyncSettled {
                session_id: "ses_1".to_string(),
                attempt: 3,
            },
        ]);

        assert_eq!(
            steps[1].effects,
            vec![SessionHandoffEffect::TimerSet {
                session_id: "ses_1".to_string(),
                timer: HandoffTimer::Echo,
                attempt: 2,
                delay_ms: HANDOFF_ECHO_TIMEOUT_MS,
            }]
        );
        assert_eq!(
            steps[2].effects,
            vec![
                SessionHandoffEffect::Sync {
                    session_id: "ses_1".to_string(),
                    attempt: 3,
                },
                SessionHandoffEffect::TimerSet {
                    session_id: "ses_1".to_string(),
                    timer: HandoffTimer::Sync,
                    attempt: 3,
                    delay_ms: HANDOFF_SYNC_TIMEOUT_MS,
                },
            ]
        );
        assert!(select_session_handoff(&steps[3].state, Some("ses_1")).is_none());
    }

    #[test]
    fn waits_for_a_disconnected_stream_then_syncs_immediately_after_reconnect() {
        let steps = replay(vec![
            set("msg_1"),
            SessionHandoffEvent::ConnectionChanged { connected: false },
            SessionHandoffEvent::PromptSettled {
                session_id: "ses_1".to_string(),
                message_id: "msg_1".to_string(),
            },
            SessionHandoffEvent::ConnectionChanged { connected: true },
        ]);

        assert_eq!(
            steps[2].effects,
            vec![SessionHandoffEffect::TimerSet {
                session_id: "ses_1".to_string(),
                timer: HandoffTimer::Echo,
                attempt: 2,
                delay_ms: HANDOFF_SEND_TIMEOUT_MS,
            }]
        );
        assert_eq!(
            steps[3].effects,
            vec![
                SessionHandoffEffect::Sync {
                    session_id: "ses_1".to_string(),
                    attempt: 2,
                },
                SessionHandoffEffect::TimerSet {
                    session_id: "ses_1".to_string(),
                    timer: HandoffTimer::Sync,
                    attempt: 2,
                    delay_ms: HANDOFF_SYNC_TIMEOUT_MS,
                },
            ]
        );
    }

    #[test]
    fn fences_old_timers_after_a_newer_prompt_replaces_the_handoff() {
        let steps = replay(vec![
            set("msg_1"),
            set("msg_2"),
            SessionHandoffEvent::SendingTimedOut {
                session_id: "ses_1".to_string(),
                attempt: 1,
            },
        ]);
        assert_eq!(
            select_session_handoff(&steps[2].state, Some("ses_1"))
                .unwrap()
                .message
                .id
                .as_str(),
            "msg_2"
        );
        assert!(steps[2].effects.is_empty());
    }

    #[test]
    fn holds_an_unsent_prompt_without_timeout_and_replaces_it_when_sending_starts() {
        let held = transition_session_handoff(
            create_session_handoff_state(true),
            SessionHandoffEvent::HandoffHeld {
                session_id: "ses_1".to_string(),
                handoff: handoff("msg_1"),
            },
        );
        assert!(held.effects.is_empty());
        assert!(select_session_handoff_held(&held.state, "ses_1", "msg_1"));

        let sending = transition_session_handoff(held.state, set("msg_1"));
        assert!(!select_session_handoff_held(
            &sending.state,
            "ses_1",
            "msg_1"
        ));
        assert_eq!(
            sending.effects,
            vec![SessionHandoffEffect::TimerSet {
                session_id: "ses_1".to_string(),
                timer: HandoffTimer::Sending,
                attempt: 2,
                delay_ms: HANDOFF_SEND_TIMEOUT_MS,
            }]
        );
    }
}
