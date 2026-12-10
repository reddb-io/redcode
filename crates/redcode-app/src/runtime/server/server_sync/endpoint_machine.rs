//! 1:1 port of `packages/app/src/runtime/server/server-sync/endpoint-machine.ts`.

use crate::runtime::server::persistence::ServerHttpBase;

/// Keeps a managed server's newest reported endpoint ahead of an older reconnect still resolving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointSyncState {
    Idle { http: ServerHttpBase, attempt: u64 },
    Resolving { http: ServerHttpBase, attempt: u64 },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointSyncEvent {
    EndpointReported { http: ServerHttpBase },
    ResolveStarted,
    ResolveSucceeded { attempt: u64, http: ServerHttpBase },
    ResolveFailed { attempt: u64 },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndpointSyncEffect {
    TransportUpdate { http: ServerHttpBase },
    StreamResync,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointSyncTransition {
    pub state: EndpointSyncState,
    pub effects: Vec<EndpointSyncEffect>,
}

pub fn create_endpoint_sync_state(http: &ServerHttpBase) -> EndpointSyncState {
    EndpointSyncState::Idle {
        http: ServerHttpBase {
            url: http.url.clone(),
            password: http.password.clone(),
        },
        attempt: 0,
    }
}

fn same_endpoint(a: &ServerHttpBase, b: &ServerHttpBase) -> bool {
    a.url == b.url && a.password == b.password
}

pub fn transition_endpoint_sync(
    state: &EndpointSyncState,
    event: EndpointSyncEvent,
) -> EndpointSyncTransition {
    if matches!(state, EndpointSyncState::Disposed) {
        return EndpointSyncTransition {
            state: state.clone(),
            effects: Vec::new(),
        };
    }
    if matches!(event, EndpointSyncEvent::Disposed) {
        return EndpointSyncTransition {
            state: EndpointSyncState::Disposed,
            effects: Vec::new(),
        };
    }

    let (current_http, current_attempt) = match state {
        EndpointSyncState::Idle { http, attempt }
        | EndpointSyncState::Resolving { http, attempt } => (http, *attempt),
        EndpointSyncState::Disposed => unreachable!(),
    };

    match event {
        EndpointSyncEvent::ResolveStarted => EndpointSyncTransition {
            state: EndpointSyncState::Resolving {
                http: current_http.clone(),
                attempt: current_attempt + 1,
            },
            effects: Vec::new(),
        },
        EndpointSyncEvent::EndpointReported { http } => {
            if same_endpoint(current_http, &http) {
                return EndpointSyncTransition {
                    state: state.clone(),
                    effects: Vec::new(),
                };
            }
            let next_http = ServerHttpBase {
                url: http.url,
                password: http.password,
            };
            EndpointSyncTransition {
                state: EndpointSyncState::Idle {
                    http: next_http.clone(),
                    attempt: current_attempt,
                },
                effects: vec![
                    EndpointSyncEffect::TransportUpdate { http: next_http },
                    EndpointSyncEffect::StreamResync,
                ],
            }
        }
        EndpointSyncEvent::ResolveFailed { attempt } => {
            if !matches!(state, EndpointSyncState::Resolving { .. }) || attempt != current_attempt {
                return EndpointSyncTransition {
                    state: state.clone(),
                    effects: Vec::new(),
                };
            }
            EndpointSyncTransition {
                state: EndpointSyncState::Idle {
                    http: current_http.clone(),
                    attempt: current_attempt,
                },
                effects: Vec::new(),
            }
        }
        EndpointSyncEvent::ResolveSucceeded { attempt, http } => {
            if !matches!(state, EndpointSyncState::Resolving { .. }) || attempt != current_attempt {
                return EndpointSyncTransition {
                    state: state.clone(),
                    effects: Vec::new(),
                };
            }
            if same_endpoint(current_http, &http) {
                return EndpointSyncTransition {
                    state: EndpointSyncState::Idle {
                        http: current_http.clone(),
                        attempt: current_attempt,
                    },
                    effects: Vec::new(),
                };
            }
            let next_http = ServerHttpBase {
                url: http.url,
                password: http.password,
            };
            EndpointSyncTransition {
                state: EndpointSyncState::Idle {
                    http: next_http.clone(),
                    attempt: current_attempt,
                },
                effects: vec![EndpointSyncEffect::TransportUpdate { http: next_http }],
            }
        }
        EndpointSyncEvent::Disposed => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(port: u16, password: &str) -> ServerHttpBase {
        ServerHttpBase {
            url: format!("http://127.0.0.1:{port}"),
            password: Some(password.to_string()),
        }
    }

    fn replay(events: Vec<EndpointSyncEvent>, initial: EndpointSyncState) -> EndpointSyncTransition {
        let mut state = initial;
        let mut effects = Vec::new();
        for event in events {
            let next = transition_endpoint_sync(&state, event);
            state = next.state;
            effects.extend(next.effects);
        }
        EndpointSyncTransition { state, effects }
    }

    #[test]
    fn keeps_an_endpoint_reported_while_an_older_reconnect_is_resolving() {
        let first = ep(4101, "first");
        let second = ep(4102, "second");
        let third = ep(4103, "third");

        let result = replay(
            vec![
                EndpointSyncEvent::ResolveStarted,
                EndpointSyncEvent::EndpointReported {
                    http: third.clone(),
                },
                EndpointSyncEvent::ResolveSucceeded {
                    attempt: 1,
                    http: second,
                },
            ],
            create_endpoint_sync_state(&first),
        );

        assert_eq!(
            result.effects,
            vec![
                EndpointSyncEffect::TransportUpdate {
                    http: third.clone()
                },
                EndpointSyncEffect::StreamResync,
            ]
        );
        assert_eq!(
            result.state,
            EndpointSyncState::Idle {
                http: third,
                attempt: 1
            }
        );
    }

    #[test]
    fn updates_once_for_a_resolved_endpoint_and_ignores_its_reactive_echo() {
        let first = ep(4101, "first");
        let second = ep(4102, "second");

        let resolved = replay(
            vec![
                EndpointSyncEvent::ResolveStarted,
                EndpointSyncEvent::ResolveSucceeded {
                    attempt: 1,
                    http: second.clone(),
                },
            ],
            create_endpoint_sync_state(&first),
        );
        assert_eq!(
            resolved.effects,
            vec![EndpointSyncEffect::TransportUpdate {
                http: second.clone()
            }]
        );
        assert!(
            transition_endpoint_sync(
                &resolved.state,
                EndpointSyncEvent::EndpointReported { http: second }
            )
            .effects
            .is_empty()
        );
    }

    #[test]
    fn ignores_stale_attempts_failures_and_every_event_after_disposal() {
        let first = ep(4101, "first");
        let second = ep(4102, "second");
        let third = ep(4103, "third");

        let resolving = replay(
            vec![
                EndpointSyncEvent::ResolveStarted,
                EndpointSyncEvent::ResolveStarted,
            ],
            create_endpoint_sync_state(&first),
        )
        .state;
        assert_eq!(
            transition_endpoint_sync(&resolving, EndpointSyncEvent::ResolveFailed { attempt: 1 })
                .state,
            resolving
        );
        let disposed = transition_endpoint_sync(&resolving, EndpointSyncEvent::Disposed).state;

        for event in [
            EndpointSyncEvent::ResolveSucceeded {
                attempt: 2,
                http: second,
            },
            EndpointSyncEvent::EndpointReported { http: third },
            EndpointSyncEvent::ResolveStarted,
        ] {
            let next = transition_endpoint_sync(&disposed, event);
            assert_eq!(next.state, disposed);
            assert!(next.effects.is_empty());
        }
    }
}
