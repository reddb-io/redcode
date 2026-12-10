//! 1:1 port of `packages/ui/src/typography/text-shimmer/machine.ts`.

use serde::{Deserialize, Serialize};

pub const TEXT_SHIMMER_SWAP_MS: u64 = 220;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum TextShimmerState {
    Inactive { attempts: u64 },
    Active { attempts: u64 },
    Fading { attempt: u64 },
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TextShimmerEvent {
    Sync {
        active: bool,
        #[serde(rename = "reducedMotion")]
        reduced_motion: bool,
    },
    Settled {
        attempt: u64,
    },
    Disposed,
}

pub const INITIAL_INACTIVE_TEXT_SHIMMER_STATE: TextShimmerState =
    TextShimmerState::Inactive { attempts: 0 };
pub const INITIAL_ACTIVE_TEXT_SHIMMER_STATE: TextShimmerState =
    TextShimmerState::Active { attempts: 0 };
pub const DISPOSED_TEXT_SHIMMER_STATE: TextShimmerState = TextShimmerState::Disposed;
pub const DISPOSED_TEXT_SHIMMER_EVENT: TextShimmerEvent = TextShimmerEvent::Disposed;

const SYNC_ACTIVE: TextShimmerEvent = TextShimmerEvent::Sync {
    active: true,
    reduced_motion: false,
};
const SYNC_ACTIVE_REDUCED: TextShimmerEvent = TextShimmerEvent::Sync {
    active: true,
    reduced_motion: true,
};
const SYNC_INACTIVE: TextShimmerEvent = TextShimmerEvent::Sync {
    active: false,
    reduced_motion: false,
};
const SYNC_INACTIVE_REDUCED: TextShimmerEvent = TextShimmerEvent::Sync {
    active: false,
    reduced_motion: true,
};

pub const fn sync_text_shimmer_event(active: bool, reduced_motion: bool) -> TextShimmerEvent {
    if active {
        if reduced_motion {
            SYNC_ACTIVE_REDUCED
        } else {
            SYNC_ACTIVE
        }
    } else if reduced_motion {
        SYNC_INACTIVE_REDUCED
    } else {
        SYNC_INACTIVE
    }
}

pub const fn create_text_shimmer_state(active: bool) -> TextShimmerState {
    if active {
        INITIAL_ACTIVE_TEXT_SHIMMER_STATE
    } else {
        INITIAL_INACTIVE_TEXT_SHIMMER_STATE
    }
}

pub const fn transition_text_shimmer(
    state: TextShimmerState,
    event: TextShimmerEvent,
) -> TextShimmerState {
    match state {
        TextShimmerState::Disposed => state,
        _ => match event {
            TextShimmerEvent::Disposed => DISPOSED_TEXT_SHIMMER_STATE,
            TextShimmerEvent::Settled { attempt } => match state {
                TextShimmerState::Fading {
                    attempt: current_attempt,
                } if attempt == current_attempt => TextShimmerState::Inactive {
                    attempts: current_attempt,
                },
                _ => state,
            },
            TextShimmerEvent::Sync {
                active,
                reduced_motion,
            } => match state {
                TextShimmerState::Inactive { attempts } => {
                    if !active {
                        state
                    } else if attempts == 0 {
                        INITIAL_ACTIVE_TEXT_SHIMMER_STATE
                    } else {
                        TextShimmerState::Active { attempts }
                    }
                }
                TextShimmerState::Active { attempts } => {
                    if active {
                        state
                    } else if reduced_motion {
                        if attempts == 0 {
                            INITIAL_INACTIVE_TEXT_SHIMMER_STATE
                        } else {
                            TextShimmerState::Inactive { attempts }
                        }
                    } else {
                        TextShimmerState::Fading {
                            attempt: attempts + 1,
                        }
                    }
                }
                TextShimmerState::Fading { attempt } => {
                    if active {
                        TextShimmerState::Active { attempts: attempt }
                    } else if reduced_motion {
                        TextShimmerState::Inactive { attempts: attempt }
                    } else {
                        state
                    }
                }
                TextShimmerState::Disposed => state,
            },
        },
    }
}

pub const fn select_text_shimmer_active(state: TextShimmerState) -> bool {
    matches!(state, TextShimmerState::Active { .. })
}

pub const fn select_text_shimmer_running(state: TextShimmerState) -> bool {
    matches!(
        state,
        TextShimmerState::Active { .. } | TextShimmerState::Fading { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(initial: TextShimmerState, events: &[TextShimmerEvent]) -> TextShimmerState {
        events
            .iter()
            .copied()
            .fold(initial, transition_text_shimmer)
    }

    fn view(state: TextShimmerState) -> (bool, bool) {
        (
            select_text_shimmer_active(state),
            select_text_shimmer_running(state),
        )
    }

    const ACTIVATE: TextShimmerEvent = sync_text_shimmer_event(true, false);
    const DEACTIVATE: TextShimmerEvent = sync_text_shimmer_event(false, false);
    const DEACTIVATE_REDUCED: TextShimmerEvent = sync_text_shimmer_event(false, true);

    #[test]
    fn inactive_shimmer_stays_put_without_a_settle_timer() {
        let state = create_text_shimmer_state(false);
        assert_eq!(state, INITIAL_INACTIVE_TEXT_SHIMMER_STATE);
        assert_eq!(view(state), (false, false));
        assert_eq!(transition_text_shimmer(state, DEACTIVATE), state);
        assert_eq!(transition_text_shimmer(state, DEACTIVATE_REDUCED), state);
        assert_eq!(
            transition_text_shimmer(state, TextShimmerEvent::Settled { attempt: 0 }),
            state
        );
    }

    #[test]
    fn active_shimmer_shows_and_runs_the_sweep() {
        let state = create_text_shimmer_state(true);
        assert_eq!(state, INITIAL_ACTIVE_TEXT_SHIMMER_STATE);
        assert_eq!(view(state), (true, true));
        assert_eq!(transition_text_shimmer(state, ACTIVATE), state);
    }

    #[test]
    fn sync_events_are_consistent_values() {
        assert_eq!(
            sync_text_shimmer_event(true, false),
            sync_text_shimmer_event(true, false)
        );
        assert_eq!(
            sync_text_shimmer_event(false, true),
            sync_text_shimmer_event(false, true)
        );
        assert_eq!(
            sync_text_shimmer_event(false, false),
            TextShimmerEvent::Sync {
                active: false,
                reduced_motion: false,
            }
        );
    }

    #[test]
    fn deactivating_fades_out_keeps_sweep_running_then_settles() {
        let fading = transition_text_shimmer(INITIAL_ACTIVE_TEXT_SHIMMER_STATE, DEACTIVATE);
        assert_eq!(fading, TextShimmerState::Fading { attempt: 1 });
        assert_eq!(view(fading), (false, true));
        assert_eq!(transition_text_shimmer(fading, DEACTIVATE), fading);

        let settled = transition_text_shimmer(fading, TextShimmerEvent::Settled { attempt: 1 });
        assert_eq!(settled, TextShimmerState::Inactive { attempts: 1 });
        assert_eq!(view(settled), (false, false));
    }

    #[test]
    fn reduced_motion_stops_sweep_at_once() {
        let state = transition_text_shimmer(INITIAL_ACTIVE_TEXT_SHIMMER_STATE, DEACTIVATE_REDUCED);
        assert_eq!(state, INITIAL_INACTIVE_TEXT_SHIMMER_STATE);
        assert_eq!(view(state), (false, false));
    }

    #[test]
    fn reduced_motion_during_fade_settles_at_once() {
        let state = run(
            INITIAL_ACTIVE_TEXT_SHIMMER_STATE,
            &[DEACTIVATE, DEACTIVATE_REDUCED],
        );
        assert_eq!(state, TextShimmerState::Inactive { attempts: 1 });
    }

    #[test]
    fn reactivating_cancels_fade_and_only_current_settle_applies() {
        let reactivated = run(INITIAL_ACTIVE_TEXT_SHIMMER_STATE, &[DEACTIVATE, ACTIVATE]);
        assert_eq!(reactivated, TextShimmerState::Active { attempts: 1 });
        assert_eq!(
            transition_text_shimmer(reactivated, TextShimmerEvent::Settled { attempt: 1 }),
            reactivated
        );

        let fading = transition_text_shimmer(reactivated, DEACTIVATE);
        assert_eq!(fading, TextShimmerState::Fading { attempt: 2 });
        assert_eq!(
            transition_text_shimmer(fading, TextShimmerEvent::Settled { attempt: 1 }),
            fading
        );
        assert_eq!(
            transition_text_shimmer(fading, TextShimmerEvent::Settled { attempt: 2 }),
            TextShimmerState::Inactive { attempts: 2 }
        );
    }

    #[test]
    fn activating_after_settled_fade_keeps_counting_attempts() {
        let state = run(
            INITIAL_ACTIVE_TEXT_SHIMMER_STATE,
            &[
                DEACTIVATE,
                TextShimmerEvent::Settled { attempt: 1 },
                ACTIVATE,
            ],
        );
        assert_eq!(state, TextShimmerState::Active { attempts: 1 });
        assert_eq!(
            transition_text_shimmer(state, DEACTIVATE),
            TextShimmerState::Fading { attempt: 2 }
        );
    }

    #[test]
    fn disposing_while_any_state_ignores_every_later_event() {
        let states = [
            INITIAL_INACTIVE_TEXT_SHIMMER_STATE,
            INITIAL_ACTIVE_TEXT_SHIMMER_STATE,
            transition_text_shimmer(INITIAL_ACTIVE_TEXT_SHIMMER_STATE, DEACTIVATE),
        ];
        for state in states {
            let disposed = transition_text_shimmer(state, DISPOSED_TEXT_SHIMMER_EVENT);
            assert_eq!(disposed, DISPOSED_TEXT_SHIMMER_STATE);
            assert_eq!(view(disposed), (false, false));
            for event in [
                ACTIVATE,
                DEACTIVATE,
                TextShimmerEvent::Settled { attempt: 1 },
                DISPOSED_TEXT_SHIMMER_EVENT,
            ] {
                assert_eq!(transition_text_shimmer(disposed, event), disposed);
            }
        }
    }
}
