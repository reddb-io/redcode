//! 1:1 port of `packages/app/src/new-session/phase-runner.ts`.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NewSessionPhase {
    Worktree,
    Mcp,
    Session,
}

impl NewSessionPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Worktree => "worktree",
            Self::Mcp => "mcp",
            Self::Session => "session",
        }
    }
}

pub const NEW_SESSION_WORKTREE_TIMEOUT_MS: u64 = 11 * 60_000;
pub const NEW_SESSION_MCP_TIMEOUT_MS: u64 = 2 * 60_000;
pub const NEW_SESSION_CREATE_TIMEOUT_MS: u64 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhaseState {
    Idle {
        issued: u64,
    },
    Running {
        issued: u64,
        attempt: u64,
        phase: NewSessionPhase,
    },
}

impl PhaseState {
    pub const fn status_str(self) -> &'static str {
        match self {
            Self::Idle { .. } => "idle",
            Self::Running { .. } => "running",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhaseEvent {
    PhaseStarted {
        phase: NewSessionPhase,
    },
    PhaseSettled {
        attempt: u64,
        phase: NewSessionPhase,
    },
    PhaseTimedOut {
        attempt: u64,
        phase: NewSessionPhase,
    },
}

pub const fn create_phase_state() -> PhaseState {
    PhaseState::Idle { issued: 0 }
}

pub const fn transition_phase(state: PhaseState, event: PhaseEvent) -> PhaseState {
    match event {
        PhaseEvent::PhaseStarted { phase } => match state {
            PhaseState::Idle { issued } => {
                let attempt = issued + 1;
                PhaseState::Running {
                    issued: attempt,
                    attempt,
                    phase,
                }
            }
            PhaseState::Running { .. } => state,
        },
        PhaseEvent::PhaseSettled { attempt, phase }
        | PhaseEvent::PhaseTimedOut { attempt, phase } => match state {
            PhaseState::Running {
                issued,
                attempt: cur_attempt,
                phase: cur_phase,
            } if cur_attempt == attempt && matches!(
                (cur_phase, phase),
                (NewSessionPhase::Worktree, NewSessionPhase::Worktree)
                    | (NewSessionPhase::Mcp, NewSessionPhase::Mcp)
                    | (NewSessionPhase::Session, NewSessionPhase::Session)
            ) =>
            {
                PhaseState::Idle { issued }
            }
            _ => state,
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSessionPhaseTimeoutError {
    pub phase: NewSessionPhase,
    pub timeout_ms: u64,
}

impl fmt::Display for NewSessionPhaseTimeoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secs = ((self.timeout_ms as f64) / 1000.0).round() as u64;
        write!(
            f,
            "New session {} phase timed out after {secs} seconds",
            self.phase.as_str()
        )
    }
}

impl std::error::Error for NewSessionPhaseTimeoutError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhaseRunError<E> {
    AlreadyActive(String),
    Timeout(NewSessionPhaseTimeoutError),
    Failed(E),
}

/// Runs sequential start phases with bounded waits. A response after its bound is reported only to `on_late`.
#[derive(Clone)]
pub struct NewSessionPhaseRunner {
    state: Arc<Mutex<PhaseState>>,
}

impl NewSessionPhaseRunner {
    pub fn state(&self) -> PhaseState {
        *self.state.lock().unwrap()
    }

    pub async fn run<T, E, Fut, FLate>(
        &self,
        phase: NewSessionPhase,
        operation: Fut,
        timeout_ms: u64,
        on_late: Option<FLate>,
    ) -> Result<T, PhaseRunError<E>>
    where
        T: Send + 'static,
        E: Send + 'static,
        Fut: Future<Output = Result<T, E>> + Send + 'static,
        FLate: FnOnce(T) + Send + 'static,
    {
        let attempt = {
            let mut guard = self.state.lock().unwrap();
            let prev = *guard;
            let next = transition_phase(prev, PhaseEvent::PhaseStarted { phase });
            match next {
                PhaseState::Running { attempt, .. } if next != prev => {
                    *guard = next;
                    attempt
                }
                _ => {
                    return Err(PhaseRunError::AlreadyActive(format!(
                        "New session {} phase is already active",
                        prev.status_str()
                    )));
                }
            }
        };

        let (tx, rx) = tokio::sync::oneshot::channel::<Result<T, E>>();
        let timed_out = Arc::new(Mutex::new(false));
        let timed_out_ref = timed_out.clone();
        let state_ref = self.state.clone();

        tokio::spawn(async move {
            let res = operation.await;
            let was_timed_out = *timed_out_ref.lock().unwrap();
            if was_timed_out {
                if let Ok(value) = res
                    && let Some(cb) = on_late
                {
                    cb(value);
                }
                return;
            }
            let _ = tx.send(res);
        });

        tokio::select! {
            biased;
            res = rx => {
                let mut guard = state_ref.lock().unwrap();
                *guard = transition_phase(*guard, PhaseEvent::PhaseSettled { attempt, phase });
                match res {
                    Ok(Ok(val)) => Ok(val),
                    Ok(Err(err)) => Err(PhaseRunError::Failed(err)),
                    Err(_) => Err(PhaseRunError::AlreadyActive("operation channel dropped".into())),
                }
            }
            () = tokio::time::sleep(Duration::from_millis(timeout_ms)) => {
                *timed_out.lock().unwrap() = true;
                let mut guard = state_ref.lock().unwrap();
                *guard = transition_phase(*guard, PhaseEvent::PhaseTimedOut { attempt, phase });
                Err(PhaseRunError::Timeout(NewSessionPhaseTimeoutError {
                    phase,
                    timeout_ms,
                }))
            }
        }
    }
}

pub fn create_new_session_phase_runner() -> NewSessionPhaseRunner {
    NewSessionPhaseRunner {
        state: Arc::new(Mutex::new(create_phase_state())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::oneshot;

    #[test]
    fn fences_stale_phase_results() {
        let started = transition_phase(
            create_phase_state(),
            PhaseEvent::PhaseStarted {
                phase: NewSessionPhase::Mcp,
            },
        );
        let stale = transition_phase(
            started,
            PhaseEvent::PhaseSettled {
                attempt: 0,
                phase: NewSessionPhase::Mcp,
            },
        );
        let wrong_phase = transition_phase(
            started,
            PhaseEvent::PhaseSettled {
                attempt: 1,
                phase: NewSessionPhase::Session,
            },
        );
        let settled = transition_phase(
            started,
            PhaseEvent::PhaseSettled {
                attempt: 1,
                phase: NewSessionPhase::Mcp,
            },
        );

        assert_eq!(stale, started);
        assert_eq!(wrong_phase, started);
        assert_eq!(settled, PhaseState::Idle { issued: 1 });
    }

    #[tokio::test]
    async fn times_out_allows_the_next_phase_and_routes_a_late_success_to_cleanup() {
        let runner = create_new_session_phase_runner();
        let (first_tx, first_rx) = oneshot::channel::<String>();
        let (late_tx, late_rx) = oneshot::channel::<String>();

        let timed = runner
            .run(
                NewSessionPhase::Session,
                async move { Ok::<String, ()>(first_rx.await.unwrap()) },
                10,
                Some(move |value| {
                    let _ = late_tx.send(value);
                }),
            )
            .await;

        assert!(matches!(timed, Err(PhaseRunError::Timeout(_))));
        assert_eq!(runner.state(), PhaseState::Idle { issued: 1 });

        let next = runner
            .run(
                NewSessionPhase::Mcp,
                async { Ok::<String, ()>("ready".into()) },
                100,
                None::<fn(String)>,
            )
            .await;
        assert_eq!(next, Ok("ready".to_string()));

        first_tx.send("created".into()).unwrap();
        assert_eq!(late_rx.await.unwrap(), "created");
    }
}
