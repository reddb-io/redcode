//! 1:1 port of `packages/app/src/runtime/server/server-sync/machine.ts`.

use crate::runtime::server::client::ServerConnectionStatus;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandshakeInfo {
    pub reset: bool,
}

/// The stream is live only after both the transport status and the server handshake arrive.
/// They can arrive in either order, and a buffered handshake from a stream that already dropped must not start a sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionSyncState {
    Idle,
    Disconnected {
        stale: bool,
        handshake: Option<HandshakeInfo>,
    },
    AwaitingHandshake {
        stale: bool,
    },
    Live,
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionSyncEvent {
    StatusChanged { status: ServerConnectionStatus },
    HandshakeReceived { reset: bool },
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionSyncEffect {
    Invalidate,
    Sync { restart: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionSyncTransition {
    pub state: ConnectionSyncState,
    pub effects: Vec<ConnectionSyncEffect>,
}

fn connect_effects(stale: bool, reset: bool) -> Vec<ConnectionSyncEffect> {
    if !stale || !reset {
        return vec![ConnectionSyncEffect::Sync { restart: false }];
    }
    vec![
        ConnectionSyncEffect::Invalidate,
        ConnectionSyncEffect::Sync { restart: true },
    ]
}

pub fn transition_connection_sync(
    state: ConnectionSyncState,
    event: ConnectionSyncEvent,
) -> ConnectionSyncTransition {
    if state == ConnectionSyncState::Disposed {
        return ConnectionSyncTransition {
            state,
            effects: Vec::new(),
        };
    }
    if event == ConnectionSyncEvent::Disposed {
        return ConnectionSyncTransition {
            state: ConnectionSyncState::Disposed,
            effects: Vec::new(),
        };
    }

    match event {
        ConnectionSyncEvent::HandshakeReceived { reset } => match state {
            ConnectionSyncState::Idle => ConnectionSyncTransition {
                state: ConnectionSyncState::Disconnected {
                    stale: false,
                    handshake: Some(HandshakeInfo { reset }),
                },
                effects: Vec::new(),
            },
            ConnectionSyncState::AwaitingHandshake { stale } => ConnectionSyncTransition {
                state: ConnectionSyncState::Live,
                effects: connect_effects(stale, reset),
            },
            ConnectionSyncState::Disconnected {
                stale,
                handshake: None,
            } => {
                if stale {
                    ConnectionSyncTransition {
                        state,
                        effects: Vec::new(),
                    }
                } else {
                    ConnectionSyncTransition {
                        state: ConnectionSyncState::Disconnected {
                            stale,
                            handshake: Some(HandshakeInfo { reset }),
                        },
                        effects: Vec::new(),
                    }
                }
            }
            _ => ConnectionSyncTransition {
                state,
                effects: Vec::new(),
            },
        },
        ConnectionSyncEvent::StatusChanged { status } => {
            if status == ServerConnectionStatus::Connected {
                match state {
                    ConnectionSyncState::Idle => ConnectionSyncTransition {
                        state: ConnectionSyncState::AwaitingHandshake { stale: false },
                        effects: Vec::new(),
                    },
                    ConnectionSyncState::Disconnected { stale, handshake } => match handshake {
                        Some(hs) => ConnectionSyncTransition {
                            state: ConnectionSyncState::Live,
                            effects: connect_effects(stale, hs.reset),
                        },
                        None => ConnectionSyncTransition {
                            state: ConnectionSyncState::AwaitingHandshake { stale },
                            effects: Vec::new(),
                        },
                    },
                    _ => ConnectionSyncTransition {
                        state,
                        effects: Vec::new(),
                    },
                }
            } else if matches!(state, ConnectionSyncState::Disconnected { .. }) {
                ConnectionSyncTransition {
                    state,
                    effects: Vec::new(),
                }
            } else {
                ConnectionSyncTransition {
                    state: ConnectionSyncState::Disconnected {
                        stale: state != ConnectionSyncState::Idle,
                        handshake: None,
                    },
                    effects: Vec::new(),
                }
            }
        }
        ConnectionSyncEvent::Disposed => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(status: ServerConnectionStatus) -> ConnectionSyncEvent {
        ConnectionSyncEvent::StatusChanged { status }
    }

    fn handshake(reset: bool) -> ConnectionSyncEvent {
        ConnectionSyncEvent::HandshakeReceived { reset }
    }

    fn replay(
        events: &[ConnectionSyncEvent],
        initial: ConnectionSyncState,
    ) -> ConnectionSyncTransition {
        let mut state = initial;
        let mut effects = Vec::new();
        for &event in events {
            let next = transition_connection_sync(state, event);
            state = next.state;
            effects.extend(next.effects);
        }
        ConnectionSyncTransition { state, effects }
    }

    #[test]
    fn does_not_sync_on_a_buffered_handshake_from_a_stream_that_already_dropped() {
        let dropped = replay(
            &[
                status(ServerConnectionStatus::Connecting),
                status(ServerConnectionStatus::Connected),
                status(ServerConnectionStatus::Reconnecting),
                handshake(true),
            ],
            ConnectionSyncState::Idle,
        );
        assert!(dropped.effects.is_empty());

        let next = replay(
            &[status(ServerConnectionStatus::Connected), handshake(true)],
            dropped.state,
        );
        assert_eq!(
            next.effects,
            vec![
                ConnectionSyncEffect::Invalidate,
                ConnectionSyncEffect::Sync { restart: true },
            ]
        );
    }

    #[test]
    fn syncs_once_per_live_connection_in_either_event_order() {
        let result = replay(
            &[
                status(ServerConnectionStatus::Connecting),
                status(ServerConnectionStatus::Connected),
                handshake(true),
                status(ServerConnectionStatus::Reconnecting),
                handshake(true),
                status(ServerConnectionStatus::Connected),
                handshake(true),
            ],
            ConnectionSyncState::Idle,
        );
        assert_eq!(
            result.effects,
            vec![
                ConnectionSyncEffect::Sync { restart: false },
                ConnectionSyncEffect::Invalidate,
                ConnectionSyncEffect::Sync { restart: true },
            ]
        );
        assert_eq!(result.state, ConnectionSyncState::Live);
    }

    #[test]
    fn keeps_cached_data_during_disconnects_and_ignores_events_after_disposal() {
        assert!(
            replay(
                &[
                    status(ServerConnectionStatus::Connecting),
                    status(ServerConnectionStatus::Reconnecting),
                    status(ServerConnectionStatus::Connecting),
                ],
                ConnectionSyncState::Idle,
            )
            .effects
            .is_empty()
        );
        let disposed = replay(
            &[
                status(ServerConnectionStatus::Connected),
                ConnectionSyncEvent::Disposed,
            ],
            ConnectionSyncState::Idle,
        )
        .state;

        for event in [
            status(ServerConnectionStatus::Reconnecting),
            status(ServerConnectionStatus::Connected),
            handshake(true),
        ] {
            let result = transition_connection_sync(disposed, event);
            assert_eq!(result.state, disposed);
            assert!(result.effects.is_empty());
        }
    }

    #[test]
    fn resumes_without_invalidating_or_restarting_when_server_replayed_the_missing_gap() {
        let result = replay(
            &[
                status(ServerConnectionStatus::Connected),
                handshake(false),
                status(ServerConnectionStatus::Reconnecting),
                status(ServerConnectionStatus::Connected),
                handshake(false),
            ],
            ConnectionSyncState::Idle,
        );
        assert_eq!(
            result.effects,
            vec![
                ConnectionSyncEffect::Sync { restart: false },
                ConnectionSyncEffect::Sync { restart: false },
            ]
        );
    }
}
