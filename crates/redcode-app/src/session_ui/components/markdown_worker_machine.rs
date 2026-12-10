//! 1:1 port of `packages/session-ui/src/components/markdown-worker-machine.ts`.

use crate::session_ui::components::markdown_stream::{Block, Projection};
use crate::session_ui::components::markdown_worker_protocol::{
    HighlightWorkerResponse, MarkdownWorkerLaneTarget, MarkdownWorkerRequest,
    MarkdownWorkerResponse, MarkdownWorkerState, apply_markdown_worker_response,
    apply_projection_blocks, should_release_markdown_worker_state,
};
use std::collections::HashMap;

/// Highlight streams kept before the least recently updated one without a request in flight is evicted.
pub const HIGHLIGHT_STREAM_LIMIT: usize = 200;

/// Cooldown after a worker's first failure; each consecutive failure doubles it, up to the maximum.
pub const WORKER_RETRY_DELAY_MS: u64 = 2_000;

pub const WORKER_RETRY_MAX_DELAY_MS: u64 = 60_000;

/// The worker fails when the oldest request in flight makes no progress across one whole window.
pub const WORKER_HANG_TIMEOUT_MS: u64 = 15_000;

/// The window until a worker's first reply, which also covers loading its bundle and first grammar over a slow link.
pub const WORKER_BOOT_TIMEOUT_MS: u64 = 60_000;

/// Insertion-ordered map preserving JS `Map` iteration and LRU semantics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderedMap<K, V> {
    entries: Vec<(K, V)>,
}

impl<K, V> Default for OrderedMap<K, V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<K: PartialEq, V> OrderedMap<K, V> {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.entries.iter().any(|(k, _)| k == key)
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }

    pub fn set(&mut self, key: K, value: V) {
        if let Some((_, existing)) = self.entries.iter_mut().find(|(k, _)| k == &key) {
            *existing = value;
        } else {
            self.entries.push((key, value));
        }
    }

    pub fn move_to_end(&mut self, key: K, value: V) {
        self.delete(&key);
        self.entries.push((key, value));
    }

    pub fn delete(&mut self, key: &K) -> Option<V> {
        let pos = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(pos).1)
    }
}

/// A request held for one worker attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerRequest {
    Parse {
        id: u64,
        text: String,
    },
    Project {
        id: u64,
        key: String,
        text: String,
        live: bool,
    },
    Highlight {
        id: u64,
        key: String,
        text: String,
        language: String,
        complete: bool,
    },
}

impl WorkerRequest {
    pub fn id(&self) -> u64 {
        match self {
            Self::Parse { id, .. }
            | Self::Project { id, .. }
            | Self::Highlight { id, .. } => *id,
        }
    }

    pub fn to_message(&self) -> MarkdownWorkerRequest {
        match self {
            Self::Parse { id, text } => MarkdownWorkerRequest::Parse {
                id: *id,
                text: text.clone(),
            },
            Self::Project {
                id,
                key,
                text,
                live,
            } => MarkdownWorkerRequest::Project {
                id: *id,
                key: key.clone(),
                text: text.clone(),
                live: *live,
            },
            Self::Highlight {
                id,
                key,
                text,
                language,
                complete,
            } => MarkdownWorkerRequest::Highlight {
                id: *id,
                key: key.clone(),
                text: text.clone(),
                language: language.clone(),
                complete: Some(*complete),
            },
        }
    }
}

/// One key's coalescing lane: `active` is posted to the worker, `queued` is the newest snapshot waiting behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkerLane {
    pub active: u64,
    pub queued: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerFailure {
    Unavailable { message: String },
    Error { message: String },
}

impl WorkerFailure {
    pub fn message(&self) -> &str {
        match self {
            Self::Unavailable { message } | Self::Error { message } => message,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerRejectReason {
    Disposed,
    Superseded,
    Unavailable { message: String },
    Error { message: String },
}

impl From<WorkerFailure> for WorkerRejectReason {
    fn from(failure: WorkerFailure) -> Self {
        match failure {
            WorkerFailure::Unavailable { message } => Self::Unavailable { message },
            WorkerFailure::Error { message } => Self::Error { message },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownWorkerReady {
    pub issued: u64,
    pub attempts: u64,
    pub failures: u32,
    pub generation_floor: u64,
    pub watched: Option<u64>,
    pub replied: bool,
    pub requests: OrderedMap<u64, WorkerRequest>,
    pub project_lanes: HashMap<String, WorkerLane>,
    pub projections: HashMap<String, Vec<Block>>,
    pub highlight_lanes: HashMap<String, WorkerLane>,
    pub highlight_streams: OrderedMap<String, MarkdownWorkerState>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownWorkerMachineState {
    Idle {
        issued: u64,
        attempts: u64,
        failures: u32,
        generation_floor: u64,
    },
    Ready(Box<MarkdownWorkerReady>),
    Failed {
        issued: u64,
        attempts: u64,
        failures: u32,
        generation_floor: u64,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownWorkerEvent {
    ParseRequested {
        text: String,
    },
    ParseAborted {
        id: u64,
    },
    ProjectRequested {
        key: String,
        text: String,
        live: bool,
    },
    ProjectDisposed {
        key: String,
    },
    HighlightRequested {
        key: String,
        text: String,
        language: String,
        complete: bool,
    },
    HighlightDisposed {
        key: String,
    },
    WorkerMessage {
        attempt: u64,
        response: MarkdownWorkerResponse,
    },
    WorkerSpawnFailed {
        attempt: u64,
        message: String,
    },
    WorkerCrashed {
        attempt: u64,
        message: String,
    },
    WatchdogFired {
        attempt: u64,
    },
    RetryReady {
        attempt: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkdownWorkerEffect {
    SpawnWorker {
        attempt: u64,
    },
    CloseWorker {
        attempt: u64,
    },
    Post {
        attempt: u64,
        message: MarkdownWorkerRequest,
    },
    ArmWatchdog {
        attempt: u64,
        delay: u64,
    },
    ScheduleRetry {
        attempt: u64,
        delay: u64,
    },
    ResolveParse {
        id: u64,
        html: String,
    },
    ResolveProject {
        id: u64,
        projection: Projection,
    },
    ResolveHighlight {
        id: u64,
        value: MarkdownWorkerState,
    },
    Reject {
        ids: Vec<u64>,
        reason: WorkerRejectReason,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownWorkerTransition {
    pub state: MarkdownWorkerMachineState,
    pub effects: Vec<MarkdownWorkerEffect>,
}

pub const INITIAL_MARKDOWN_WORKER_STATE: MarkdownWorkerMachineState =
    MarkdownWorkerMachineState::Idle {
        issued: 0,
        attempts: 0,
        failures: 0,
        generation_floor: 0,
    };

pub const EMPTY_WORKER_EFFECTS: &[MarkdownWorkerEffect] = &[];

#[derive(Clone, Copy, PartialEq, Eq)]
enum LaneField {
    Project,
    Highlight,
}

pub fn transition_markdown_worker(
    state: &MarkdownWorkerMachineState,
    event: MarkdownWorkerEvent,
) -> MarkdownWorkerTransition {
    match event {
        MarkdownWorkerEvent::ParseRequested { .. }
        | MarkdownWorkerEvent::ProjectRequested { .. }
        | MarkdownWorkerEvent::HighlightRequested { .. } => request(state, event),
        MarkdownWorkerEvent::RetryReady { attempt } => match state {
            MarkdownWorkerMachineState::Failed {
                issued,
                attempts,
                failures,
                generation_floor,
                ..
            } if *attempts == attempt => MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Idle {
                    issued: *issued,
                    attempts: *attempts,
                    failures: *failures,
                    generation_floor: *generation_floor,
                },
                effects: vec![],
            },
            _ => MarkdownWorkerTransition {
                state: state.clone(),
                effects: vec![],
            },
        },
        other => {
            let MarkdownWorkerMachineState::Ready(ready) = state else {
                return MarkdownWorkerTransition {
                    state: state.clone(),
                    effects: vec![],
                };
            };
            match other {
                MarkdownWorkerEvent::ParseAborted { id } => {
                    if !matches!(ready.requests.get(&id), Some(WorkerRequest::Parse { .. })) {
                        return MarkdownWorkerTransition {
                            state: state.clone(),
                            effects: vec![],
                        };
                    }
                    let mut next = ready.clone();
                    next.requests.delete(&id);
                    MarkdownWorkerTransition {
                        state: MarkdownWorkerMachineState::Ready(next),
                        effects: vec![MarkdownWorkerEffect::Reject {
                            ids: vec![id],
                            reason: WorkerRejectReason::Disposed,
                        }],
                    }
                }
                MarkdownWorkerEvent::ProjectDisposed { key } => {
                    dispose(ready, LaneField::Project, &key)
                }
                MarkdownWorkerEvent::HighlightDisposed { key } => {
                    dispose(ready, LaneField::Highlight, &key)
                }
                MarkdownWorkerEvent::WorkerMessage { attempt, response } => {
                    if attempt != ready.attempts {
                        return MarkdownWorkerTransition {
                            state: state.clone(),
                            effects: vec![],
                        };
                    }
                    let mut next = ready.clone();
                    next.replied = true;
                    handle_message(&next, response)
                }
                MarkdownWorkerEvent::WorkerSpawnFailed { attempt, message } => {
                    if attempt != ready.attempts {
                        return MarkdownWorkerTransition {
                            state: state.clone(),
                            effects: vec![],
                        };
                    }
                    fail(ready, WorkerFailure::Unavailable { message })
                }
                MarkdownWorkerEvent::WorkerCrashed { attempt, message } => {
                    if attempt != ready.attempts {
                        return MarkdownWorkerTransition {
                            state: state.clone(),
                            effects: vec![],
                        };
                    }
                    fail(ready, WorkerFailure::Error { message })
                }
                MarkdownWorkerEvent::WatchdogFired { attempt } => {
                    if attempt != ready.attempts {
                        return MarkdownWorkerTransition {
                            state: state.clone(),
                            effects: vec![],
                        };
                    }
                    if ready.requests.is_empty() {
                        let mut next = ready.clone();
                        next.watched = None;
                        return MarkdownWorkerTransition {
                            state: MarkdownWorkerMachineState::Ready(next),
                            effects: vec![],
                        };
                    }
                    let oldest = ready.requests.keys().next().copied();
                    if oldest == ready.watched {
                        return fail(
                            ready,
                            WorkerFailure::Error {
                                message: "Markdown worker timed out".to_owned(),
                            },
                        );
                    }
                    let mut next = ready.clone();
                    next.watched = oldest;
                    let delay = watchdog_delay(&next);
                    MarkdownWorkerTransition {
                        state: MarkdownWorkerMachineState::Ready(next),
                        effects: vec![MarkdownWorkerEffect::ArmWatchdog {
                            attempt: ready.attempts,
                            delay,
                        }],
                    }
                }
                MarkdownWorkerEvent::ParseRequested { .. }
                | MarkdownWorkerEvent::ProjectRequested { .. }
                | MarkdownWorkerEvent::HighlightRequested { .. }
                | MarkdownWorkerEvent::RetryReady { .. } => unreachable!(),
            }
        }
    }
}

fn request(
    state: &MarkdownWorkerMachineState,
    event: MarkdownWorkerEvent,
) -> MarkdownWorkerTransition {
    match state {
        MarkdownWorkerMachineState::Failed {
            issued,
            attempts,
            failures,
            generation_floor,
            message,
        } => {
            let id = issued + 1;
            MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Failed {
                    issued: id,
                    attempts: *attempts,
                    failures: *failures,
                    generation_floor: *generation_floor,
                    message: message.clone(),
                },
                effects: vec![MarkdownWorkerEffect::Reject {
                    ids: vec![id],
                    reason: WorkerRejectReason::Unavailable {
                        message: message.clone(),
                    },
                }],
            }
        }
        MarkdownWorkerMachineState::Ready(ready) => {
            let id = ready.issued + 1;
            let req = request_message(event, id);
            admit(ready, req, vec![])
        }
        MarkdownWorkerMachineState::Idle {
            issued,
            attempts,
            failures,
            generation_floor,
        } => {
            let id = issued + 1;
            let attempt = attempts + 1;
            let req = request_message(event, id);
            let fresh = MarkdownWorkerReady {
                issued: *issued,
                attempts: attempt,
                failures: *failures,
                generation_floor: *generation_floor,
                watched: None,
                replied: false,
                requests: OrderedMap::default(),
                project_lanes: HashMap::new(),
                projections: HashMap::new(),
                highlight_lanes: HashMap::new(),
                highlight_streams: OrderedMap::default(),
            };
            admit(
                &fresh,
                req,
                vec![MarkdownWorkerEffect::SpawnWorker { attempt }],
            )
        }
    }
}

fn request_message(event: MarkdownWorkerEvent, id: u64) -> WorkerRequest {
    match event {
        MarkdownWorkerEvent::ParseRequested { text } => WorkerRequest::Parse { id, text },
        MarkdownWorkerEvent::ProjectRequested { key, text, live } => {
            WorkerRequest::Project { id, key, text, live }
        }
        MarkdownWorkerEvent::HighlightRequested {
            key,
            text,
            language,
            complete,
        } => WorkerRequest::Highlight {
            id,
            key,
            text,
            language,
            complete,
        },
        _ => unreachable!(),
    }
}

fn admit(
    state: &MarkdownWorkerReady,
    req: WorkerRequest,
    mut spawn: Vec<MarkdownWorkerEffect>,
) -> MarkdownWorkerTransition {
    let mut next = state.clone();
    let req_id = req.id();
    next.issued = req_id;
    next.requests.set(req_id, req.clone());

    let keyed = match &req {
        WorkerRequest::Parse { .. } => None,
        WorkerRequest::Project { key, .. } => Some((LaneField::Project, key.clone())),
        WorkerRequest::Highlight { key, .. } => Some((LaneField::Highlight, key.clone())),
    };

    if let Some((field, ref key)) = keyed {
        let existing_lane = match field {
            LaneField::Project => next.project_lanes.get(key).copied(),
            LaneField::Highlight => next.highlight_lanes.get(key).copied(),
        };
        if let Some(lane) = existing_lane {
            if let Some(prev_queued) = lane.queued {
                next.requests.delete(&prev_queued);
            }
            let updated_lane = WorkerLane {
                active: lane.active,
                queued: Some(req_id),
            };
            match field {
                LaneField::Project => {
                    next.project_lanes.insert(key.clone(), updated_lane);
                }
                LaneField::Highlight => {
                    next.highlight_lanes.insert(key.clone(), updated_lane);
                }
            }
            let effects = match lane.queued {
                None => vec![],
                Some(superseded) => vec![MarkdownWorkerEffect::Reject {
                    ids: vec![superseded],
                    reason: WorkerRejectReason::Superseded,
                }],
            };
            return MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Ready(Box::new(next)),
                effects,
            };
        }
    }

    let arm = state.watched.is_none();
    spawn.push(MarkdownWorkerEffect::Post {
        attempt: state.attempts,
        message: req.to_message(),
    });
    if arm {
        next.watched = Some(req_id);
        spawn.push(MarkdownWorkerEffect::ArmWatchdog {
            attempt: state.attempts,
            delay: watchdog_delay(state),
        });
    }

    if let Some((field, key)) = keyed {
        let lane = WorkerLane {
            active: req_id,
            queued: None,
        };
        match field {
            LaneField::Project => {
                next.project_lanes.insert(key, lane);
            }
            LaneField::Highlight => {
                next.highlight_lanes.insert(key, lane);
            }
        }
    }

    MarkdownWorkerTransition {
        state: MarkdownWorkerMachineState::Ready(Box::new(next)),
        effects: spawn,
    }
}

fn dispose(
    state: &MarkdownWorkerReady,
    field: LaneField,
    key: &str,
) -> MarkdownWorkerTransition {
    let lane = match field {
        LaneField::Project => state.project_lanes.get(key).copied(),
        LaneField::Highlight => state.highlight_lanes.get(key).copied(),
    };
    let stream = if field == LaneField::Highlight {
        state.highlight_streams.get(&key.to_owned()).cloned()
    } else {
        None
    };
    let projection = if field == LaneField::Project {
        state.projections.get(key)
    } else {
        None
    };

    if lane.is_none() && stream.is_none() && projection.is_none() {
        return MarkdownWorkerTransition {
            state: MarkdownWorkerMachineState::Ready(Box::new(state.clone())),
            effects: vec![],
        };
    }

    let mut ids = Vec::new();
    if let Some(l) = lane {
        ids.push(l.active);
        if let Some(q) = l.queued {
            ids.push(q);
        }
    }

    let mut next = state.clone();
    for &id in &ids {
        next.requests.delete(&id);
    }
    match field {
        LaneField::Project => {
            next.project_lanes.remove(key);
            next.projections.remove(key);
        }
        LaneField::Highlight => {
            next.highlight_lanes.remove(key);
            if let Some(ref s) = stream {
                next.generation_floor = next.generation_floor.max(s.generation);
                next.highlight_streams.delete(&key.to_owned());
            }
        }
    }

    let post = dispose_effect(
        state,
        if field == LaneField::Project {
            MarkdownWorkerLaneTarget::Project
        } else {
            MarkdownWorkerLaneTarget::Highlight
        },
        key,
    );
    let mut effects = Vec::new();
    if !ids.is_empty() {
        effects.push(MarkdownWorkerEffect::Reject {
            ids,
            reason: WorkerRejectReason::Disposed,
        });
    }
    effects.push(post);

    MarkdownWorkerTransition {
        state: MarkdownWorkerMachineState::Ready(Box::new(next)),
        effects,
    }
}

fn handle_message(
    state: &MarkdownWorkerReady,
    response: MarkdownWorkerResponse,
) -> MarkdownWorkerTransition {
    let response_id = match &response {
        MarkdownWorkerResponse::Parse { id, .. }
        | MarkdownWorkerResponse::Project { id, .. }
        | MarkdownWorkerResponse::Error { id, .. } => *id,
        MarkdownWorkerResponse::Highlight(h) => h.id,
    };

    let Some(entry) = state.requests.get(&response_id).cloned() else {
        return MarkdownWorkerTransition {
            state: MarkdownWorkerMachineState::Ready(Box::new(state.clone())),
            effects: vec![],
        };
    };

    match (response, entry) {
        (MarkdownWorkerResponse::Error { message, .. }, entry) => refused(state, &entry, message),
        (
            MarkdownWorkerResponse::Parse { html, .. },
            WorkerRequest::Parse { id, .. },
        ) => {
            let mut next = state.clone();
            next.failures = 0;
            next.requests.delete(&id);
            MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Ready(Box::new(next)),
                effects: vec![MarkdownWorkerEffect::ResolveParse { id, html }],
            }
        }
        (
            MarkdownWorkerResponse::Project { from, blocks, .. },
            WorkerRequest::Project { id, key, text, .. },
        ) => projected(state, id, &key, text, from, blocks),
        (
            MarkdownWorkerResponse::Highlight(h),
            WorkerRequest::Highlight {
                id, key, complete, ..
            },
        ) => highlighted(state, id, &key, complete, h),
        _ => MarkdownWorkerTransition {
            state: MarkdownWorkerMachineState::Ready(Box::new(state.clone())),
            effects: vec![],
        },
    }
}

fn projected(
    state: &MarkdownWorkerReady,
    id: u64,
    key: &str,
    text: String,
    from: usize,
    response_blocks: Vec<Block>,
) -> MarkdownWorkerTransition {
    let (mut next, mut next_effects) = advance(state, LaneField::Project, key, id);
    let previous = state.projections.get(key).map(Vec::as_slice);

    if from > previous.map(<[Block]>::len).unwrap_or(0) {
        next.projections.remove(key);
        let mut effects = vec![
            MarkdownWorkerEffect::Reject {
                ids: vec![id],
                reason: WorkerRejectReason::Error {
                    message: "Markdown projection out of sync".to_owned(),
                },
            },
            dispose_effect(state, MarkdownWorkerLaneTarget::Project, key),
        ];
        effects.append(&mut next_effects);
        return MarkdownWorkerTransition {
            state: MarkdownWorkerMachineState::Ready(Box::new(next)),
            effects,
        };
    }

    let blocks = apply_projection_blocks(previous, from, &response_blocks);
    next.projections.insert(key.to_owned(), blocks.clone());
    let mut effects = vec![MarkdownWorkerEffect::ResolveProject {
        id,
        projection: Projection { text, blocks },
    }];
    effects.append(&mut next_effects);
    MarkdownWorkerTransition {
        state: MarkdownWorkerMachineState::Ready(Box::new(next)),
        effects,
    }
}

fn highlighted(
    state: &MarkdownWorkerReady,
    id: u64,
    key: &str,
    complete: bool,
    response: HighlightWorkerResponse,
) -> MarkdownWorkerTransition {
    let latest = state
        .highlight_lanes
        .get(key)
        .and_then(|l| l.queued)
        .unwrap_or(id);
    let (mut next, mut next_effects) = advance(state, LaneField::Highlight, key, id);
    let key_owned = key.to_owned();
    let previous = state.highlight_streams.get(&key_owned);

    let floor_seed = if previous.is_none() && state.generation_floor > 0 {
        Some(MarkdownWorkerState {
            id: 0,
            generation: state.generation_floor,
            language: String::new(),
            stable: vec![],
            unstable: vec![],
        })
    } else {
        None
    };

    let value = apply_markdown_worker_response(previous.or(floor_seed.as_ref()), response);
    let resolve = MarkdownWorkerEffect::ResolveHighlight {
        id,
        value: value.clone(),
    };

    if should_release_markdown_worker_state(complete, Some(latest), id) {
        if previous.is_some() {
            next.highlight_streams.delete(&key_owned);
        }
        let mut effects = vec![resolve];
        effects.append(&mut next_effects);
        return MarkdownWorkerTransition {
            state: MarkdownWorkerMachineState::Ready(Box::new(next)),
            effects,
        };
    }

    next.highlight_streams.move_to_end(key_owned, value);
    let evicted = if next.highlight_streams.len() > HIGHLIGHT_STREAM_LIMIT {
        next.highlight_streams
            .keys()
            .find(|k| !next.highlight_lanes.contains_key(*k))
            .cloned()
    } else {
        None
    };

    let mut effects = vec![resolve];
    if let Some(evicted_key) = evicted
        && let Some(dropped) = next.highlight_streams.delete(&evicted_key)
    {
        next.generation_floor = next.generation_floor.max(dropped.generation);
        effects.push(dispose_effect(
            state,
            MarkdownWorkerLaneTarget::Highlight,
            &evicted_key,
        ));
    }
    effects.append(&mut next_effects);

    MarkdownWorkerTransition {
        state: MarkdownWorkerMachineState::Ready(Box::new(next)),
        effects,
    }
}

fn refused(
    state: &MarkdownWorkerReady,
    entry: &WorkerRequest,
    message: String,
) -> MarkdownWorkerTransition {
    let id = entry.id();
    let reject = MarkdownWorkerEffect::Reject {
        ids: vec![id],
        reason: WorkerRejectReason::Error { message },
    };

    match entry {
        WorkerRequest::Parse { .. } => {
            let mut next = state.clone();
            next.failures = 0;
            next.requests.delete(&id);
            MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Ready(Box::new(next)),
                effects: vec![reject],
            }
        }
        WorkerRequest::Project { key, .. } => {
            let (mut next, mut next_effects) = advance(state, LaneField::Project, key, id);
            next.projections.remove(key);
            let mut effects = vec![
                reject,
                dispose_effect(state, MarkdownWorkerLaneTarget::Project, key),
            ];
            effects.append(&mut next_effects);
            MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Ready(Box::new(next)),
                effects,
            }
        }
        WorkerRequest::Highlight { key, .. } => {
            let (mut next, mut next_effects) = advance(state, LaneField::Highlight, key, id);
            if let Some(stream) = next.highlight_streams.delete(key) {
                next.generation_floor = next.generation_floor.max(stream.generation);
            }
            let mut effects = vec![
                reject,
                dispose_effect(state, MarkdownWorkerLaneTarget::Highlight, key),
            ];
            effects.append(&mut next_effects);
            MarkdownWorkerTransition {
                state: MarkdownWorkerMachineState::Ready(Box::new(next)),
                effects,
            }
        }
    }
}

fn dispose_effect(
    state: &MarkdownWorkerReady,
    target: MarkdownWorkerLaneTarget,
    key: &str,
) -> MarkdownWorkerEffect {
    MarkdownWorkerEffect::Post {
        attempt: state.attempts,
        message: MarkdownWorkerRequest::Dispose {
            target,
            key: key.to_owned(),
        },
    }
}

fn advance(
    state: &MarkdownWorkerReady,
    field: LaneField,
    key: &str,
    entry_id: u64,
) -> (MarkdownWorkerReady, Vec<MarkdownWorkerEffect>) {
    let mut next = state.clone();
    next.failures = 0;
    next.requests.delete(&entry_id);

    let lane = match field {
        LaneField::Project => state.project_lanes.get(key).copied(),
        LaneField::Highlight => state.highlight_lanes.get(key).copied(),
    };
    let queued = lane.filter(|l| l.active == entry_id).and_then(|l| l.queued);
    let promoted = queued.and_then(|q| state.requests.get(&q).cloned());

    if lane.is_some_and(|l| l.active == entry_id) {
        match (field, queued) {
            (LaneField::Project, None) => {
                next.project_lanes.remove(key);
            }
            (LaneField::Project, Some(q)) => {
                next.project_lanes.insert(
                    key.to_owned(),
                    WorkerLane {
                        active: q,
                        queued: None,
                    },
                );
            }
            (LaneField::Highlight, None) => {
                next.highlight_lanes.remove(key);
            }
            (LaneField::Highlight, Some(q)) => {
                next.highlight_lanes.insert(
                    key.to_owned(),
                    WorkerLane {
                        active: q,
                        queued: None,
                    },
                );
            }
        }
    }

    let effects = match promoted {
        Some(req) => vec![MarkdownWorkerEffect::Post {
            attempt: state.attempts,
            message: req.to_message(),
        }],
        None => vec![],
    };

    (next, effects)
}

fn fail(state: &MarkdownWorkerReady, reason: WorkerFailure) -> MarkdownWorkerTransition {
    let failures = state.failures + 1;
    let ids: Vec<u64> = state.requests.keys().copied().collect();
    let shift = (failures - 1).min(30);
    let delay = WORKER_RETRY_DELAY_MS
        .saturating_mul(1u64 << shift)
        .min(WORKER_RETRY_MAX_DELAY_MS);
    let generation_floor = state
        .highlight_streams
        .values()
        .fold(state.generation_floor, |floor, stream| {
            floor.max(stream.generation)
        });
    let message = reason.message().to_owned();

    let mut effects = vec![MarkdownWorkerEffect::CloseWorker {
        attempt: state.attempts,
    }];
    if !ids.is_empty() {
        effects.push(MarkdownWorkerEffect::Reject {
            ids,
            reason: reason.into(),
        });
    }
    effects.push(MarkdownWorkerEffect::ScheduleRetry {
        attempt: state.attempts,
        delay,
    });

    MarkdownWorkerTransition {
        state: MarkdownWorkerMachineState::Failed {
            issued: state.issued,
            attempts: state.attempts,
            failures,
            generation_floor,
            message,
        },
        effects,
    }
}

fn watchdog_delay(state: &MarkdownWorkerReady) -> u64 {
    if state.replied {
        WORKER_HANG_TIMEOUT_MS
    } else {
        WORKER_BOOT_TIMEOUT_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_ui::components::markdown_stream::BlockMode;

    struct Run {
        state: MarkdownWorkerMachineState,
        effects: Vec<MarkdownWorkerEffect>,
    }

    fn replay(events: Vec<MarkdownWorkerEvent>, initial: MarkdownWorkerMachineState) -> Run {
        let mut state = initial;
        let mut effects = Vec::new();
        for event in events {
            let next = transition_markdown_worker(&state, event);
            state = next.state;
            effects.extend(next.effects);
        }
        Run { state, effects }
    }

    fn parse(text: &str) -> MarkdownWorkerEvent {
        MarkdownWorkerEvent::ParseRequested {
            text: text.to_owned(),
        }
    }

    fn project(key: &str, text: &str, live: bool) -> MarkdownWorkerEvent {
        MarkdownWorkerEvent::ProjectRequested {
            key: key.to_owned(),
            text: text.to_owned(),
            live,
        }
    }

    fn highlight(key: &str, text: &str, complete: bool) -> MarkdownWorkerEvent {
        MarkdownWorkerEvent::HighlightRequested {
            key: key.to_owned(),
            text: text.to_owned(),
            language: "ts".to_owned(),
            complete,
        }
    }

    fn reply(response: MarkdownWorkerResponse, attempt: u64) -> MarkdownWorkerEvent {
        MarkdownWorkerEvent::WorkerMessage { attempt, response }
    }

    fn highlighted(id: u64, key: &str, reset: bool) -> MarkdownWorkerResponse {
        MarkdownWorkerResponse::Highlight(HighlightWorkerResponse {
            id,
            key: key.to_owned(),
            language: "ts".to_owned(),
            reset,
            stable: vec![("const".to_owned(), String::new())],
            unstable: vec![(" x".to_owned(), String::new())],
        })
    }

    fn projected(id: u64, key: &str, from: usize, blocks: Vec<Block>) -> MarkdownWorkerResponse {
        MarkdownWorkerResponse::Project {
            id,
            key: key.to_owned(),
            from,
            blocks,
        }
    }

    fn block(raw: &str) -> Block {
        Block {
            raw: raw.to_owned(),
            src: raw.to_owned(),
            mode: BlockMode::Full,
            language: None,
            complete: None,
        }
    }

    fn posted(effects: &[MarkdownWorkerEffect]) -> Vec<u64> {
        effects
            .iter()
            .filter_map(|e| match e {
                MarkdownWorkerEffect::Post {
                    message: MarkdownWorkerRequest::Parse { id, .. },
                    ..
                }
                | MarkdownWorkerEffect::Post {
                    message: MarkdownWorkerRequest::Project { id, .. },
                    ..
                }
                | MarkdownWorkerEffect::Post {
                    message: MarkdownWorkerRequest::Highlight { id, .. },
                    ..
                } => Some(*id),
                _ => None,
            })
            .collect()
    }

    fn disposals(effects: &[MarkdownWorkerEffect]) -> Vec<String> {
        effects
            .iter()
            .filter_map(|e| match e {
                MarkdownWorkerEffect::Post {
                    message: MarkdownWorkerRequest::Dispose { target, key },
                    ..
                } => {
                    let t = match target {
                        MarkdownWorkerLaneTarget::Project => "project",
                        MarkdownWorkerLaneTarget::Highlight => "highlight",
                    };
                    Some(format!("{t}:{key}"))
                }
                _ => None,
            })
            .collect()
    }

    fn rejected(effects: &[MarkdownWorkerEffect], kind: Option<&str>) -> Vec<u64> {
        effects
            .iter()
            .filter_map(|e| match e {
                MarkdownWorkerEffect::Reject { ids, reason } => {
                    let r_kind = match reason {
                        WorkerRejectReason::Disposed => "disposed",
                        WorkerRejectReason::Superseded => "superseded",
                        WorkerRejectReason::Unavailable { .. } => "unavailable",
                        WorkerRejectReason::Error { .. } => "error",
                    };
                    if kind.is_none_or(|k| k == r_kind) {
                        Some(ids.clone())
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .flatten()
            .collect()
    }

    fn ready(state: &MarkdownWorkerMachineState) -> &MarkdownWorkerReady {
        match state {
            MarkdownWorkerMachineState::Ready(r) => r,
            other => panic!("expected Ready, got {other:?}"),
        }
    }

    #[test]
    fn crash_rejects_every_request_once_cools_down_then_new_worker_serves_next() {
        let crashed = replay(
            vec![
                parse("text"),
                project("p", "text", true),
                highlight("h", "const x", false),
                MarkdownWorkerEvent::WorkerCrashed {
                    attempt: 1,
                    message: "boom".to_owned(),
                },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert!(matches!(crashed.state, MarkdownWorkerMachineState::Failed { .. }));
        assert_eq!(rejected(&crashed.effects, Some("error")), vec![1, 2, 3]);
        assert_eq!(
            crashed.effects.last(),
            Some(&MarkdownWorkerEffect::ScheduleRetry {
                attempt: 1,
                delay: WORKER_RETRY_DELAY_MS
            })
        );

        let cooling = replay(
            vec![highlight("h", "const x", false), project("p", "text", true)],
            crashed.state,
        );
        assert_eq!(rejected(&cooling.effects, Some("unavailable")), vec![4, 5]);
        assert!(!cooling
            .effects
            .iter()
            .any(|e| matches!(e, MarkdownWorkerEffect::SpawnWorker { .. })));

        let retried = replay(
            vec![
                MarkdownWorkerEvent::RetryReady { attempt: 1 },
                highlight("h", "const x", false),
            ],
            cooling.state,
        );
        assert_eq!(
            retried.effects[0],
            MarkdownWorkerEffect::SpawnWorker { attempt: 2 }
        );
        assert_eq!(
            retried.effects[1],
            MarkdownWorkerEffect::Post {
                attempt: 2,
                message: MarkdownWorkerRequest::Highlight {
                    id: 6,
                    key: "h".to_owned(),
                    text: "const x".to_owned(),
                    language: "ts".to_owned(),
                    complete: Some(false),
                }
            }
        );
        assert_eq!(ready(&retried.state).attempts, 2);
    }

    #[test]
    fn spawn_failed_rejects_unavailable_settles_once_and_retries() {
        let failed = replay(
            vec![
                parse("text"),
                MarkdownWorkerEvent::WorkerSpawnFailed {
                    attempt: 1,
                    message: "blocked".to_owned(),
                },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert!(matches!(failed.state, MarkdownWorkerMachineState::Failed { .. }));
        assert_eq!(rejected(&failed.effects, Some("unavailable")), vec![1]);

        let dup = transition_markdown_worker(
            &failed.state,
            MarkdownWorkerEvent::WorkerCrashed {
                attempt: 1,
                message: "late".to_owned(),
            },
        );
        assert_eq!(dup.state, failed.state);
        assert!(dup.effects.is_empty());

        let retried = replay(
            vec![MarkdownWorkerEvent::RetryReady { attempt: 1 }, parse("text")],
            failed.state,
        );
        assert_eq!(
            retried.effects[0],
            MarkdownWorkerEffect::SpawnWorker { attempt: 2 }
        );
    }

    #[test]
    fn consecutive_failures_back_off_and_reply_resets_backoff() {
        let first = replay(
            vec![
                parse("text"),
                MarkdownWorkerEvent::WorkerCrashed {
                    attempt: 1,
                    message: "boom".to_owned(),
                },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        let second = replay(
            vec![
                MarkdownWorkerEvent::RetryReady { attempt: 1 },
                parse("text"),
                MarkdownWorkerEvent::WorkerCrashed {
                    attempt: 2,
                    message: "boom".to_owned(),
                },
            ],
            first.state,
        );
        assert_eq!(
            second.effects.last(),
            Some(&MarkdownWorkerEffect::ScheduleRetry {
                attempt: 2,
                delay: WORKER_RETRY_DELAY_MS * 2
            })
        );

        let recovered = replay(
            vec![
                MarkdownWorkerEvent::RetryReady { attempt: 2 },
                parse("text"),
                reply(
                    MarkdownWorkerResponse::Parse {
                        id: 3,
                        html: "<p>".to_owned(),
                    },
                    3,
                ),
                parse("text"),
                MarkdownWorkerEvent::WorkerCrashed {
                    attempt: 3,
                    message: "boom".to_owned(),
                },
            ],
            second.state,
        );
        assert_eq!(
            recovered.effects.last(),
            Some(&MarkdownWorkerEffect::ScheduleRetry {
                attempt: 3,
                delay: WORKER_RETRY_DELAY_MS
            })
        );
    }

    #[test]
    fn events_from_replaced_worker_leave_live_one_untouched() {
        let live = replay(
            vec![
                highlight("h", "const x", false),
                MarkdownWorkerEvent::WorkerCrashed {
                    attempt: 1,
                    message: "boom".to_owned(),
                },
                MarkdownWorkerEvent::RetryReady { attempt: 1 },
                highlight("h", "const x", false),
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        )
        .state;

        for event in [
            reply(highlighted(2, "h", true), 1),
            MarkdownWorkerEvent::WorkerCrashed {
                attempt: 1,
                message: "late".to_owned(),
            },
            MarkdownWorkerEvent::WorkerSpawnFailed {
                attempt: 1,
                message: "late".to_owned(),
            },
            MarkdownWorkerEvent::WatchdogFired { attempt: 1 },
            MarkdownWorkerEvent::RetryReady { attempt: 1 },
        ] {
            let next = transition_markdown_worker(&live, event);
            assert_eq!(next.state, live);
            assert!(next.effects.is_empty());
        }
    }

    #[test]
    fn batch_of_more_than_200_code_blocks_rejects_none() {
        let keys: Vec<String> = (0..250).map(|i| format!("block:{i}")).collect();
        let requested = replay(
            keys.iter().map(|k| highlight(k, "const x", true)).collect(),
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert!(rejected(&requested.effects, None).is_empty());
        assert_eq!(posted(&requested.effects).len(), 250);

        let settled = replay(
            keys.iter()
                .enumerate()
                .map(|(i, k)| reply(highlighted((i + 1) as u64, k, true), 1))
                .collect(),
            requested.state,
        );
        assert_eq!(
            settled
                .effects
                .iter()
                .filter(|e| matches!(e, MarkdownWorkerEffect::ResolveHighlight { .. }))
                .count(),
            250
        );
        assert_eq!(ready(&settled.state).highlight_streams.len(), 0);
    }

    #[test]
    fn past_limit_oldest_idle_stream_is_evicted_and_active_stream_is_kept() {
        let mut events = Vec::new();
        for i in 0..HIGHLIGHT_STREAM_LIMIT {
            let k = format!("block:{i}");
            events.push(highlight(&k, "const x", false));
            events.push(reply(highlighted((i + 1) as u64, &k, true), 1));
        }
        let idle = replay(events, INITIAL_MARKDOWN_WORKER_STATE);
        let before = ready(&idle.state)
            .highlight_streams
            .get(&"block:1".to_owned())
            .unwrap()
            .generation;

        let next = replay(
            vec![
                highlight("block:0", "const xy", false),
                highlight("fresh", "const x", false),
                reply(highlighted(202, "fresh", true), 1),
            ],
            idle.state,
        );
        assert!(rejected(&next.effects, None).is_empty());
        assert_eq!(disposals(&next.effects), vec!["highlight:block:1"]);
        let streams = &ready(&next.state).highlight_streams;
        assert!(streams.contains_key(&"block:0".to_owned()));
        assert!(!streams.contains_key(&"block:1".to_owned()));
        assert_eq!(streams.len(), HIGHLIGHT_STREAM_LIMIT);

        let restarted = replay(
            vec![
                highlight("block:1", "const xyz", false),
                reply(highlighted(203, "block:1", true), 1),
            ],
            next.state,
        );
        let generation = restarted
            .effects
            .iter()
            .find_map(|e| match e {
                MarkdownWorkerEffect::ResolveHighlight { value, .. } => Some(value.generation),
                _ => None,
            })
            .unwrap();
        assert!(generation > before);
    }

    #[test]
    fn highlight_and_projection_errors_and_out_of_sync_reset_cleanly() {
        let h_run = replay(
            vec![
                highlight("h", "a", false),
                reply(highlighted(1, "h", true), 1),
                highlight("h", "ab", false),
                highlight("h", "abc", false),
                reply(
                    MarkdownWorkerResponse::Error {
                        id: 2,
                        key: Some("h".to_owned()),
                        message: "lexer".to_owned(),
                    },
                    1,
                ),
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(rejected(&h_run.effects, Some("error")), vec![2]);
        assert_eq!(disposals(&h_run.effects), vec!["highlight:h"]);
        assert!(!ready(&h_run.state).highlight_streams.contains_key(&"h".to_owned()));
        assert_eq!(ready(&h_run.state).generation_floor, 1);

        let p_run = replay(
            vec![
                project("p", "a", true),
                reply(projected(1, "p", 0, vec![block("a")]), 1),
                project("p", "ab", true),
                project("p", "abc", true),
                reply(
                    MarkdownWorkerResponse::Error {
                        id: 2,
                        key: Some("p".to_owned()),
                        message: "boom".to_owned(),
                    },
                    1,
                ),
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(rejected(&p_run.effects, Some("error")), vec![2]);
        assert!(!ready(&p_run.state).projections.contains_key("p"));

        let oos = replay(
            vec![
                project("p", "a", true),
                reply(projected(1, "p", 0, vec![block("a")]), 1),
                project("p", "a b c", true),
                reply(projected(2, "p", 3, vec![block("d")]), 1),
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(rejected(&oos.effects, Some("error")), vec![2]);
        assert_eq!(disposals(&oos.effects), vec!["project:p"]);
        let recovered = replay(
            vec![
                project("p", "a b c d", true),
                reply(projected(3, "p", 0, vec![block("a"), block("b c d")]), 1),
            ],
            oos.state,
        );
        assert!(recovered.effects.iter().any(|e| matches!(
            e,
            MarkdownWorkerEffect::ResolveProject { id: 3, projection }
                if projection.blocks == vec![block("a"), block("b c d")]
        )));
    }

    #[test]
    fn shared_keys_keep_project_and_highlight_caches_isolated() {
        let proj_disp = replay(
            vec![
                project("shared", "text", true),
                highlight("shared", "const x", false),
                MarkdownWorkerEvent::ProjectDisposed {
                    key: "shared".to_owned(),
                },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(disposals(&proj_disp.effects), vec!["project:shared"]);
        assert_eq!(rejected(&proj_disp.effects, Some("disposed")), vec![1]);
        assert_eq!(
            ready(&proj_disp.state).highlight_lanes.get("shared"),
            Some(&WorkerLane {
                active: 2,
                queued: None
            })
        );

        let hi_disp = replay(
            vec![
                project("shared", "text", true),
                highlight("shared", "const x", false),
                MarkdownWorkerEvent::HighlightDisposed {
                    key: "shared".to_owned(),
                },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(disposals(&hi_disp.effects), vec!["highlight:shared"]);
        assert_eq!(rejected(&hi_disp.effects, Some("disposed")), vec![2]);
        assert_eq!(
            ready(&hi_disp.state).project_lanes.get("shared"),
            Some(&WorkerLane {
                active: 1,
                queued: None
            })
        );
    }

    #[test]
    fn coalescing_lanes_parse_abort_and_watchdog_match_ts_suite() {
        let run = replay(
            vec![
                highlight("code", "1", false),
                highlight("code", "2", false),
                highlight("code", "3", false),
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(posted(&run.effects), vec![1]);
        assert_eq!(rejected(&run.effects, Some("superseded")), vec![2]);
        assert_eq!(
            posted(&transition_markdown_worker(&run.state, reply(highlighted(1, "code", true), 1)).effects),
            vec![3]
        );

        let aborted = replay(
            vec![
                parse("text"),
                reply(
                    MarkdownWorkerResponse::Parse {
                        id: 1,
                        html: String::new(),
                    },
                    1,
                ),
                parse("text"),
                MarkdownWorkerEvent::ParseAborted { id: 2 },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(rejected(&aborted.effects, Some("disposed")), vec![2]);

        let booting = replay(
            vec![highlight("h", "const x", false), parse("text")],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert!(booting.effects.contains(&MarkdownWorkerEffect::ArmWatchdog {
            attempt: 1,
            delay: WORKER_BOOT_TIMEOUT_MS
        }));
        let booted = replay(
            vec![
                reply(highlighted(1, "h", true), 1),
                MarkdownWorkerEvent::WatchdogFired { attempt: 1 },
            ],
            booting.state,
        );
        assert!(matches!(booted.state, MarkdownWorkerMachineState::Ready(_)));
        assert!(booted.effects.contains(&MarkdownWorkerEffect::ArmWatchdog {
            attempt: 1,
            delay: WORKER_HANG_TIMEOUT_MS
        }));
        let stalled = transition_markdown_worker(
            &booted.state,
            MarkdownWorkerEvent::WatchdogFired { attempt: 1 },
        );
        assert!(matches!(stalled.state, MarkdownWorkerMachineState::Failed { .. }));

        let disarmed = replay(
            vec![
                parse("text"),
                reply(
                    MarkdownWorkerResponse::Parse {
                        id: 1,
                        html: String::new(),
                    },
                    1,
                ),
                MarkdownWorkerEvent::WatchdogFired { attempt: 1 },
            ],
            INITIAL_MARKDOWN_WORKER_STATE,
        );
        assert_eq!(ready(&disarmed.state).watched, None);
    }
}
