//! 1:1 port of `packages/app/src/runtime/server/request-queue-machine.ts`.

use regex::Regex;
use std::sync::LazyLock;
use url::Url;

pub const REQUEST_QUEUE_LIMIT: usize = 4;
pub const REQUEST_QUEUE_SLOW_LIMIT: usize = 2;
pub const REQUEST_STALL_MS: f64 = 2_000.0;
pub const REQUEST_STALL_COOLDOWN_MS: f64 = 10_000.0;

const SLOW_REQUEST_PATHS: [&str; 2] = ["/api/vcs", "/api/worktree"];

static SESSION_MESSAGE_PATH_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/api/session/[^/]+/message$").unwrap());

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RequestQueueConfig {
    pub limit: usize,
    pub slow_limit: usize,
    pub stall_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RequestPriority {
    Low = 0,
    Navigation = 1,
    Write = 2,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestEntry {
    pub id: u64,
    pub method: String,
    pub url: String,
    pub at: f64,
    pub slow: bool,
    pub priority: RequestPriority,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestStallItem {
    pub method: String,
    pub url: String,
    pub ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestStallSnapshot {
    pub limit: usize,
    pub inflight: Vec<RequestStallItem>,
    pub queued: Vec<RequestStallItem>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RequestQueueState {
    Running {
        next_id: u64,
        warned_at: f64,
        inflight: Vec<RequestEntry>,
    },
    Queued {
        next_id: u64,
        warned_at: f64,
        inflight: Vec<RequestEntry>,
        waiting: Vec<RequestEntry>,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RequestQueueEvent {
    RequestArrived {
        method: String,
        url: String,
        slow: bool,
        priority: RequestPriority,
        now: f64,
    },
    RequestSettled {
        id: u64,
        now: f64,
    },
    RequestAborted {
        id: u64,
        now: f64,
    },
    WatchDue {
        now: f64,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RequestQueueEffect {
    RequestStart { id: u64 },
    RequestCancel { ids: Vec<u64> },
    WatcherStart { delay_ms: f64 },
    WatcherStop,
    LogStall { data: RequestStallSnapshot },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestClassification {
    Bypass,
    Managed {
        slow: bool,
        setup: bool,
        priority: RequestPriority,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestQueueTransition {
    pub state: RequestQueueState,
    pub effects: Vec<RequestQueueEffect>,
}

pub fn create_request_queue_state() -> RequestQueueState {
    RequestQueueState::Running {
        next_id: 1,
        warned_at: f64::NEG_INFINITY,
        inflight: Vec::new(),
    }
}

pub fn select_inflight_count(state: &RequestQueueState) -> usize {
    match state {
        RequestQueueState::Running { inflight, .. }
        | RequestQueueState::Queued { inflight, .. } => inflight.len(),
        RequestQueueState::Disposed => 0,
    }
}

pub fn select_queued_count(state: &RequestQueueState) -> usize {
    match state {
        RequestQueueState::Queued { waiting, .. } => waiting.len(),
        _ => 0,
    }
}

pub fn select_queue_disposed(state: &RequestQueueState) -> bool {
    matches!(state, RequestQueueState::Disposed)
}

pub fn is_request_inflight(state: &RequestQueueState, id: u64) -> bool {
    match state {
        RequestQueueState::Running { inflight, .. }
        | RequestQueueState::Queued { inflight, .. } => inflight.iter().any(|e| e.id == id),
        RequestQueueState::Disposed => false,
    }
}

/// Writes and navigation-critical reads jump ahead of background indexes and older transcript pages.
pub fn classify_request(method: &str, url: &Url) -> RequestClassification {
    let pathname = url.path();
    if pathname == "/api/event" {
        return RequestClassification::Bypass;
    }

    let mut has_cursor = false;
    let mut has_before = false;
    let mut has_type = false;
    let mut order_is_asc = false;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "cursor" => has_cursor = true,
            "before" => has_before = true,
            "type" => has_type = true,
            "order" if v == "asc" => order_is_asc = true,
            _ => {}
        }
    }

    let initial_messages = SESSION_MESSAGE_PATH_RE.is_match(pathname)
        && !has_cursor
        && !has_before
        && !has_type
        && !order_is_asc;

    let slow = SLOW_REQUEST_PATHS
        .iter()
        .any(|path| pathname == *path || pathname.starts_with(&format!("{path}/")));
    let setup = method == "POST" && pathname == "/api/worktree";
    let priority = if method != "GET" {
        RequestPriority::Write
    } else if pathname == "/api/session" || initial_messages {
        RequestPriority::Navigation
    } else {
        RequestPriority::Low
    };

    RequestClassification::Managed {
        slow,
        setup,
        priority,
    }
}

fn can_start(inflight: &[RequestEntry], slow: bool, config: &RequestQueueConfig) -> bool {
    if inflight.len() >= config.limit {
        return false;
    }
    if !slow {
        return true;
    }
    inflight.iter().filter(|e| e.slow).count() < config.slow_limit
}

fn describe(entry: &RequestEntry, now: f64) -> RequestStallItem {
    RequestStallItem {
        method: entry.method.clone(),
        url: entry.url.clone(),
        ms: now - entry.at,
    }
}

pub fn transition_request_queue(
    state: RequestQueueState,
    event: RequestQueueEvent,
    config: RequestQueueConfig,
) -> RequestQueueTransition {
    if matches!(state, RequestQueueState::Disposed) {
        return RequestQueueTransition {
            state,
            effects: Vec::new(),
        };
    }

    match event {
        RequestQueueEvent::RequestArrived {
            method,
            url,
            slow,
            priority,
            now,
        } => match state {
            RequestQueueState::Running {
                next_id,
                warned_at,
                mut inflight,
            } => {
                let entry = RequestEntry {
                    id: next_id,
                    method,
                    url,
                    at: now,
                    slow,
                    priority,
                };
                let new_next_id = next_id + 1;
                if can_start(&inflight, entry.slow, &config) {
                    let id = entry.id;
                    inflight.push(entry);
                    RequestQueueTransition {
                        state: RequestQueueState::Running {
                            next_id: new_next_id,
                            warned_at,
                            inflight,
                        },
                        effects: vec![RequestQueueEffect::RequestStart { id }],
                    }
                } else {
                    RequestQueueTransition {
                        state: RequestQueueState::Queued {
                            next_id: new_next_id,
                            warned_at,
                            inflight,
                            waiting: vec![entry],
                        },
                        effects: vec![RequestQueueEffect::WatcherStart {
                            delay_ms: config.stall_ms,
                        }],
                    }
                }
            }
            RequestQueueState::Queued {
                next_id,
                warned_at,
                mut inflight,
                mut waiting,
            } => {
                let entry = RequestEntry {
                    id: next_id,
                    method,
                    url,
                    at: now,
                    slow,
                    priority,
                };
                let new_next_id = next_id + 1;
                if can_start(&inflight, entry.slow, &config) {
                    let id = entry.id;
                    inflight.push(entry);
                    RequestQueueTransition {
                        state: RequestQueueState::Queued {
                            next_id: new_next_id,
                            warned_at,
                            inflight,
                            waiting,
                        },
                        effects: vec![RequestQueueEffect::RequestStart { id }],
                    }
                } else {
                    match waiting.iter().position(|item| item.priority < entry.priority) {
                        Some(pos) => waiting.insert(pos, entry),
                        None => waiting.push(entry),
                    }
                    RequestQueueTransition {
                        state: RequestQueueState::Queued {
                            next_id: new_next_id,
                            warned_at,
                            inflight,
                            waiting,
                        },
                        effects: Vec::new(),
                    }
                }
            }
            RequestQueueState::Disposed => unreachable!(),
        },

        RequestQueueEvent::RequestSettled { id, now }
        | RequestQueueEvent::RequestAborted { id, now } => {
            let is_settled = matches!(event, RequestQueueEvent::RequestSettled { .. });
            match state {
                RequestQueueState::Running {
                    next_id,
                    warned_at,
                    mut inflight,
                } => {
                    if let Some(idx) = inflight.iter().position(|e| e.id == id) {
                        inflight.remove(idx);
                    }
                    RequestQueueTransition {
                        state: RequestQueueState::Running {
                            next_id,
                            warned_at,
                            inflight,
                        },
                        effects: Vec::new(),
                    }
                }
                RequestQueueState::Queued {
                    next_id,
                    warned_at,
                    mut inflight,
                    mut waiting,
                } => {
                    let Some(idx) = inflight.iter().position(|e| e.id == id) else {
                        if is_settled {
                            return RequestQueueTransition {
                                state: RequestQueueState::Queued {
                                    next_id,
                                    warned_at,
                                    inflight,
                                    waiting,
                                },
                                effects: Vec::new(),
                            };
                        }
                        if let Some(pos) = waiting.iter().position(|e| e.id == id) {
                            waiting.remove(pos);
                            if waiting.is_empty() {
                                return RequestQueueTransition {
                                    state: RequestQueueState::Running {
                                        next_id,
                                        warned_at,
                                        inflight,
                                    },
                                    effects: vec![RequestQueueEffect::WatcherStop],
                                };
                            }
                        }
                        return RequestQueueTransition {
                            state: RequestQueueState::Queued {
                                next_id,
                                warned_at,
                                inflight,
                                waiting,
                            },
                            effects: Vec::new(),
                        };
                    };

                    inflight.remove(idx);
                    let Some(next_idx) = waiting
                        .iter()
                        .position(|entry| can_start(&inflight, entry.slow, &config))
                    else {
                        return RequestQueueTransition {
                            state: RequestQueueState::Queued {
                                next_id,
                                warned_at,
                                inflight,
                                waiting,
                            },
                            effects: Vec::new(),
                        };
                    };

                    let mut promoted = waiting.remove(next_idx);
                    promoted.at = now;
                    let promoted_id = promoted.id;
                    inflight.push(promoted);
                    let start = RequestQueueEffect::RequestStart { id: promoted_id };

                    if waiting.is_empty() {
                        RequestQueueTransition {
                            state: RequestQueueState::Running {
                                next_id,
                                warned_at,
                                inflight,
                            },
                            effects: vec![RequestQueueEffect::WatcherStop, start],
                        }
                    } else {
                        RequestQueueTransition {
                            state: RequestQueueState::Queued {
                                next_id,
                                warned_at,
                                inflight,
                                waiting,
                            },
                            effects: vec![start],
                        }
                    }
                }
                RequestQueueState::Disposed => unreachable!(),
            }
        }

        RequestQueueEvent::WatchDue { now } => match state {
            RequestQueueState::Queued {
                next_id,
                warned_at,
                inflight,
                waiting,
            } => {
                let oldest = waiting.iter().fold(now, |acc, entry| acc.min(entry.at));
                let waited = now - oldest;
                if waited >= config.stall_ms && now - warned_at >= REQUEST_STALL_COOLDOWN_MS {
                    let snapshot = RequestStallSnapshot {
                        limit: config.limit,
                        inflight: inflight.iter().map(|e| describe(e, now)).collect(),
                        queued: waiting.iter().map(|e| describe(e, now)).collect(),
                    };
                    RequestQueueTransition {
                        state: RequestQueueState::Queued {
                            next_id,
                            warned_at: now,
                            inflight,
                            waiting,
                        },
                        effects: vec![
                            RequestQueueEffect::WatcherStart {
                                delay_ms: config.stall_ms,
                            },
                            RequestQueueEffect::LogStall { data: snapshot },
                        ],
                    }
                } else {
                    let delay_ms = if waited >= config.stall_ms {
                        config.stall_ms
                    } else {
                        (config.stall_ms - waited).max(1.0)
                    };
                    RequestQueueTransition {
                        state: RequestQueueState::Queued {
                            next_id,
                            warned_at,
                            inflight,
                            waiting,
                        },
                        effects: vec![RequestQueueEffect::WatcherStart { delay_ms }],
                    }
                }
            }
            other => RequestQueueTransition {
                state: other,
                effects: Vec::new(),
            },
        },

        RequestQueueEvent::Disposed => match state {
            RequestQueueState::Running { inflight, .. } => {
                let effects = if inflight.is_empty() {
                    Vec::new()
                } else {
                    vec![RequestQueueEffect::RequestCancel {
                        ids: inflight.into_iter().map(|e| e.id).collect(),
                    }]
                };
                RequestQueueTransition {
                    state: RequestQueueState::Disposed,
                    effects,
                }
            }
            RequestQueueState::Queued {
                inflight, waiting, ..
            } => {
                let ids: Vec<u64> = waiting
                    .into_iter()
                    .chain(inflight)
                    .map(|e| e.id)
                    .collect();
                RequestQueueTransition {
                    state: RequestQueueState::Disposed,
                    effects: vec![
                        RequestQueueEffect::WatcherStop,
                        RequestQueueEffect::RequestCancel { ids },
                    ],
                }
            }
            RequestQueueState::Disposed => unreachable!(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: RequestQueueConfig = RequestQueueConfig {
        limit: 1,
        slow_limit: 1,
        stall_ms: 2_000.0,
    };

    fn arrive(url: &str, now: f64, priority: RequestPriority, slow: bool) -> RequestQueueEvent {
        RequestQueueEvent::RequestArrived {
            method: if priority == RequestPriority::Write {
                "POST".to_string()
            } else {
                "GET".to_string()
            },
            url: url.to_string(),
            slow,
            priority,
            now,
        }
    }

    fn replay(events: Vec<RequestQueueEvent>) -> RequestQueueTransition {
        let mut state = create_request_queue_state();
        let mut effects = Vec::new();
        for event in events {
            let next = transition_request_queue(state, event, CONFIG);
            state = next.state;
            effects.extend(next.effects);
        }
        RequestQueueTransition { state, effects }
    }

    #[test]
    fn removes_an_aborted_waiter_without_ever_starting_it() {
        let queued = replay(vec![
            arrive("/stuck", 0.0, RequestPriority::Low, false),
            arrive("/second", 0.0, RequestPriority::Low, false),
        ]);
        let aborted = transition_request_queue(
            queued.state,
            RequestQueueEvent::RequestAborted { id: 2, now: 10.0 },
            CONFIG,
        );
        assert_eq!(select_queued_count(&aborted.state), 0);
        assert_eq!(select_inflight_count(&aborted.state), 1);
        assert_eq!(aborted.effects, vec![RequestQueueEffect::WatcherStop]);
    }

    #[test]
    fn inserts_writes_ahead_of_background_reads_without_starving_stall_diagnostics() {
        let queued = replay(vec![
            arrive("/busy", 0.0, RequestPriority::Low, false),
            arrive("/background", 0.0, RequestPriority::Low, false),
            arrive("/write", 1_900.0, RequestPriority::Write, false),
        ]);
        match &queued.state {
            RequestQueueState::Queued { waiting, .. } => {
                let urls: Vec<&str> = waiting.iter().map(|e| e.url.as_str()).collect();
                assert_eq!(urls, vec!["/write", "/background"]);
            }
            _ => panic!("expected queued state"),
        }
        let watched = transition_request_queue(
            queued.state,
            RequestQueueEvent::WatchDue { now: 2_000.0 },
            CONFIG,
        );
        assert_eq!(watched.effects.len(), 2);
        assert!(matches!(
            watched.effects[0],
            RequestQueueEffect::WatcherStart { .. }
        ));
        assert!(matches!(
            watched.effects[1],
            RequestQueueEffect::LogStall { .. }
        ));
    }

    #[test]
    fn disposal_cancels_every_request_and_ignores_later_events() {
        let queued = replay(vec![
            arrive("/busy", 0.0, RequestPriority::Low, false),
            arrive("/a", 0.0, RequestPriority::Low, false),
            arrive("/b", 0.0, RequestPriority::Low, false),
        ])
        .state;
        let disposed = transition_request_queue(queued, RequestQueueEvent::Disposed, CONFIG);
        assert_eq!(
            disposed.effects,
            vec![
                RequestQueueEffect::WatcherStop,
                RequestQueueEffect::RequestCancel {
                    ids: vec![2, 3, 1]
                },
            ]
        );
        let late = transition_request_queue(
            disposed.state.clone(),
            arrive("/late", 1.0, RequestPriority::Low, false),
            CONFIG,
        );
        assert_eq!(late.state, disposed.state);
        assert!(late.effects.is_empty());
    }
}
