//! 1:1 port of `packages/ui/src/components/typewriter-machine.ts`.

use serde::{Deserialize, Serialize};

pub const TYPEWRITER_INITIAL_DELAY_MS: u64 = 200;
pub const TYPEWRITER_LINGER_MS: u64 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TypewriterCursor {
    None,
    Solid,
    Blinking,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum TypewriterState {
    Empty {
        attempts: usize,
    },
    Typing {
        attempt: usize,
        text: String,
        chars: Vec<char>,
        index: usize,
    },
    Lingering {
        attempt: usize,
        text: String,
    },
    Done {
        attempts: usize,
        text: String,
    },
    Disposed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum TypewriterEvent {
    #[serde(rename = "sync", rename_all = "camelCase")]
    Sync {
        text: Option<String>,
        reduced_motion: bool,
    },
    #[serde(rename = "typing.step")]
    TypingStep { attempt: usize },
    #[serde(rename = "linger.ended")]
    LingerEnded { attempt: usize },
    #[serde(rename = "disposed")]
    Disposed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TypewriterScheduleKind {
    Initial,
    Step,
    Linger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum TypewriterEffect {
    None,
    Clear,
    Schedule {
        kind: TypewriterScheduleKind,
        attempt: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypewriterTransition {
    pub state: TypewriterState,
    pub effect: TypewriterEffect,
}

pub const INITIAL_EMPTY_TYPEWRITER_STATE: TypewriterState = TypewriterState::Empty { attempts: 0 };
pub const DISPOSED_TYPEWRITER_STATE: TypewriterState = TypewriterState::Disposed;
pub const DISPOSED_TYPEWRITER_EVENT: TypewriterEvent = TypewriterEvent::Disposed;

const NONE: TypewriterEffect = TypewriterEffect::None;
const CLEAR: TypewriterEffect = TypewriterEffect::Clear;

pub fn typing_step_delay_ms(roll: f64, jitter: f64) -> f64 {
    if roll < 0.05 {
        return 150.0 + jitter * 100.0;
    }
    if roll < 0.15 {
        return 80.0 + jitter * 60.0;
    }
    30.0 + jitter * 50.0
}

pub fn transition_typewriter(
    state: &TypewriterState,
    event: TypewriterEvent,
) -> TypewriterTransition {
    if matches!(state, TypewriterState::Disposed) {
        return TypewriterTransition {
            state: state.clone(),
            effect: NONE,
        };
    }

    let timed = matches!(
        state,
        TypewriterState::Typing { .. } | TypewriterState::Lingering { .. }
    );

    match event {
        TypewriterEvent::Disposed => TypewriterTransition {
            state: DISPOSED_TYPEWRITER_STATE,
            effect: if timed { CLEAR } else { NONE },
        },
        TypewriterEvent::Sync {
            text,
            reduced_motion,
        } => sync(state, text, reduced_motion),
        TypewriterEvent::TypingStep { attempt } => match state {
            TypewriterState::Typing {
                attempt: current_attempt,
                text,
                chars,
                index,
            } if attempt == *current_attempt => {
                if index + 1 < chars.len() {
                    TypewriterTransition {
                        state: TypewriterState::Typing {
                            attempt: *current_attempt,
                            text: text.clone(),
                            chars: chars.clone(),
                            index: index + 1,
                        },
                        effect: TypewriterEffect::Schedule {
                            kind: TypewriterScheduleKind::Step,
                            attempt: *current_attempt,
                        },
                    }
                } else {
                    TypewriterTransition {
                        state: TypewriterState::Lingering {
                            attempt: *current_attempt,
                            text: text.clone(),
                        },
                        effect: TypewriterEffect::Schedule {
                            kind: TypewriterScheduleKind::Linger,
                            attempt: *current_attempt,
                        },
                    }
                }
            }
            _ => TypewriterTransition {
                state: state.clone(),
                effect: NONE,
            },
        },
        TypewriterEvent::LingerEnded { attempt } => match state {
            TypewriterState::Lingering {
                attempt: current_attempt,
                text,
            } if attempt == *current_attempt => TypewriterTransition {
                state: TypewriterState::Done {
                    attempts: *current_attempt,
                    text: text.clone(),
                },
                effect: NONE,
            },
            _ => TypewriterTransition {
                state: state.clone(),
                effect: NONE,
            },
        },
    }
}

fn sync(
    state: &TypewriterState,
    text: Option<String>,
    reduced_motion: bool,
) -> TypewriterTransition {
    let timed = matches!(
        state,
        TypewriterState::Typing { .. } | TypewriterState::Lingering { .. }
    );
    let attempts = match state {
        TypewriterState::Empty { attempts } | TypewriterState::Done { attempts, .. } => *attempts,
        TypewriterState::Typing { attempt, .. } | TypewriterState::Lingering { attempt, .. } => {
            *attempt
        }
        TypewriterState::Disposed => {
            return TypewriterTransition {
                state: DISPOSED_TYPEWRITER_STATE,
                effect: NONE,
            };
        }
    };
    let text = text.unwrap_or_default();

    if text.is_empty() {
        if matches!(state, TypewriterState::Empty { .. }) {
            return TypewriterTransition {
                state: state.clone(),
                effect: NONE,
            };
        }
        return TypewriterTransition {
            state: if attempts == 0 {
                INITIAL_EMPTY_TYPEWRITER_STATE
            } else {
                TypewriterState::Empty { attempts }
            },
            effect: if timed { CLEAR } else { NONE },
        };
    }

    if reduced_motion {
        if matches!(state, TypewriterState::Done { text: existing, .. } if existing == &text) {
            return TypewriterTransition {
                state: state.clone(),
                effect: NONE,
            };
        }
        return TypewriterTransition {
            state: TypewriterState::Done { attempts, text },
            effect: if timed { CLEAR } else { NONE },
        };
    }

    if matches!(
        state,
        TypewriterState::Typing { text: existing, .. }
            | TypewriterState::Lingering { text: existing, .. }
            | TypewriterState::Done { text: existing, .. }
            if existing == &text
    ) {
        return TypewriterTransition {
            state: state.clone(),
            effect: NONE,
        };
    }

    let next_attempt = attempts + 1;
    let chars: Vec<char> = text.chars().collect();
    TypewriterTransition {
        state: TypewriterState::Typing {
            attempt: next_attempt,
            text,
            chars,
            index: 0,
        },
        effect: TypewriterEffect::Schedule {
            kind: TypewriterScheduleKind::Initial,
            attempt: next_attempt,
        },
    }
}

pub fn select_typewriter_displayed(state: &TypewriterState) -> String {
    match state {
        TypewriterState::Empty { .. } | TypewriterState::Disposed => String::new(),
        TypewriterState::Typing { chars, index, .. } => chars[..*index].iter().collect(),
        TypewriterState::Lingering { text, .. } | TypewriterState::Done { text, .. } => {
            text.clone()
        }
    }
}

pub fn select_typewriter_cursor(state: &TypewriterState) -> TypewriterCursor {
    match state {
        TypewriterState::Typing { .. } => TypewriterCursor::Solid,
        TypewriterState::Lingering { .. } => TypewriterCursor::Blinking,
        TypewriterState::Empty { .. }
        | TypewriterState::Done { .. }
        | TypewriterState::Disposed => TypewriterCursor::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(state: &TypewriterState, events: Vec<TypewriterEvent>) -> TypewriterTransition {
        events.into_iter().fold(
            TypewriterTransition {
                state: state.clone(),
                effect: TypewriterEffect::None,
            },
            |result, event| transition_typewriter(&result.state, event),
        )
    }

    fn sync_event(text: Option<&str>, reduced_motion: bool) -> TypewriterEvent {
        TypewriterEvent::Sync {
            text: text.map(str::to_owned),
            reduced_motion,
        }
    }

    fn step(attempt: usize) -> TypewriterEvent {
        TypewriterEvent::TypingStep { attempt }
    }

    fn linger_ended(attempt: usize) -> TypewriterEvent {
        TypewriterEvent::LingerEnded { attempt }
    }

    fn view(state: &TypewriterState) -> (String, TypewriterCursor) {
        (
            select_typewriter_displayed(state),
            select_typewriter_cursor(state),
        )
    }

    // --- empty text ---

    #[test]
    fn mounting_with_none_or_empty_renders_nothing_and_arms_nothing() {
        for text in [None, Some("")] {
            let next = transition_typewriter(&INITIAL_EMPTY_TYPEWRITER_STATE, sync_event(text, false));

            assert_eq!(next.state, INITIAL_EMPTY_TYPEWRITER_STATE);
            assert_eq!(next.effect, TypewriterEffect::None);
            assert_eq!(view(&next.state), (String::new(), TypewriterCursor::None));
        }
    }

    #[test]
    fn clearing_text_mid_typing_clears_partial_text_and_cursor() {
        let typing = run(
            &INITIAL_EMPTY_TYPEWRITER_STATE,
            vec![sync_event(Some("Hello"), false), step(1), step(1), step(1)],
        );
        assert_eq!(
            view(&typing.state),
            ("Hel".to_owned(), TypewriterCursor::Solid)
        );

        let cleared = transition_typewriter(&typing.state, sync_event(Some(""), false));
        assert_eq!(cleared.state, TypewriterState::Empty { attempts: 1 });
        assert_eq!(cleared.effect, TypewriterEffect::Clear);
        assert_eq!(view(&cleared.state), (String::new(), TypewriterCursor::None));
        assert_eq!(
            transition_typewriter(&cleared.state, step(1)).state,
            cleared.state
        );
    }

    #[test]
    fn clearing_text_while_cursor_lingers_hides_it_at_once() {
        let lingering = run(
            &INITIAL_EMPTY_TYPEWRITER_STATE,
            vec![sync_event(Some("Hi"), false), step(1), step(1)],
        );
        assert!(matches!(lingering.state, TypewriterState::Lingering { .. }));

        let cleared = transition_typewriter(&lingering.state, sync_event(None, false));
        assert_eq!(cleared.effect, TypewriterEffect::Clear);
        assert_eq!(view(&cleared.state), (String::new(), TypewriterCursor::None));
        assert_eq!(
            transition_typewriter(&cleared.state, linger_ended(1)).state,
            cleared.state
        );
    }

    #[test]
    fn clearing_finished_text_needs_no_timer_to_be_cleared() {
        let done = run(
            &INITIAL_EMPTY_TYPEWRITER_STATE,
            vec![
                sync_event(Some("Hi"), false),
                step(1),
                step(1),
                linger_ended(1),
            ],
        );
        let cleared = transition_typewriter(&done.state, sync_event(Some(""), false));

        assert_eq!(cleared.state, TypewriterState::Empty { attempts: 1 });
        assert_eq!(cleared.effect, TypewriterEffect::None);
    }

    // --- typing ---

    #[test]
    fn types_each_character_behind_solid_cursor_lingers_with_blinking_then_hides_it() {
        let started = transition_typewriter(&INITIAL_EMPTY_TYPEWRITER_STATE, sync_event(Some("Hi"), false));
        assert_eq!(
            started.effect,
            TypewriterEffect::Schedule {
                kind: TypewriterScheduleKind::Initial,
                attempt: 1,
            }
        );
        assert_eq!(view(&started.state), (String::new(), TypewriterCursor::Solid));

        let first = transition_typewriter(&started.state, step(1));
        assert_eq!(
            first.effect,
            TypewriterEffect::Schedule {
                kind: TypewriterScheduleKind::Step,
                attempt: 1,
            }
        );
        assert_eq!(view(&first.state), ("H".to_owned(), TypewriterCursor::Solid));

        let typed = transition_typewriter(&first.state, step(1));
        assert_eq!(
            typed.effect,
            TypewriterEffect::Schedule {
                kind: TypewriterScheduleKind::Linger,
                attempt: 1,
            }
        );
        assert_eq!(
            view(&typed.state),
            ("Hi".to_owned(), TypewriterCursor::Blinking)
        );

        let done = transition_typewriter(&typed.state, linger_ended(1));
        assert_eq!(done.effect, TypewriterEffect::None);
        assert_eq!(view(&done.state), ("Hi".to_owned(), TypewriterCursor::None));
    }

    #[test]
    fn same_text_again_changes_nothing() {
        let typing = run(
            &INITIAL_EMPTY_TYPEWRITER_STATE,
            vec![sync_event(Some("Hi"), false), step(1)],
        );
        assert_eq!(
            transition_typewriter(&typing.state, sync_event(Some("Hi"), false)).state,
            typing.state
        );

        let done = run(&typing.state, vec![step(1), linger_ended(1)]);
        assert_eq!(
            transition_typewriter(&done.state, sync_event(Some("Hi"), false)).state,
            done.state
        );
    }

    #[test]
    fn new_text_restarts_with_new_attempt_and_ignores_old_timers() {
        let replaced = run(
            &INITIAL_EMPTY_TYPEWRITER_STATE,
            vec![
                sync_event(Some("Hi"), false),
                step(1),
                sync_event(Some("Bye"), false),
            ],
        );

        assert_eq!(
            replaced.effect,
            TypewriterEffect::Schedule {
                kind: TypewriterScheduleKind::Initial,
                attempt: 2,
            }
        );
        assert_eq!(
            view(&replaced.state),
            (String::new(), TypewriterCursor::Solid)
        );
        assert_eq!(
            transition_typewriter(&replaced.state, step(1)).state,
            replaced.state
        );
        assert_eq!(
            view(&transition_typewriter(&replaced.state, step(2)).state),
            ("B".to_owned(), TypewriterCursor::Solid)
        );
    }

    #[test]
    fn each_timeout_only_applies_to_its_own_phase() {
        let typing = run(
            &INITIAL_EMPTY_TYPEWRITER_STATE,
            vec![sync_event(Some("Hi"), false)],
        );
        assert_eq!(
            transition_typewriter(&typing.state, linger_ended(1)).state,
            typing.state
        );

        let lingering = run(&typing.state, vec![step(1), step(1)]);
        assert_eq!(
            transition_typewriter(&lingering.state, step(1)).state,
            lingering.state
        );
        assert_eq!(
            transition_typewriter(&lingering.state, linger_ended(2)).state,
            lingering.state
        );
    }

    #[test]
    fn never_splits_a_surrogate_pair() {
        let displayed: Vec<String> = (0..=3)
            .map(|count| {
                let mut events = vec![sync_event(Some("A🚀B"), false)];
                for _ in 0..count {
                    events.push(step(1));
                }
                select_typewriter_displayed(&run(&INITIAL_EMPTY_TYPEWRITER_STATE, events).state)
            })
            .collect();

        assert_eq!(displayed, vec!["", "A", "A🚀", "A🚀B"]);
    }

    #[test]
    fn step_delays_stay_in_their_bands() {
        assert_eq!(typing_step_delay_ms(0.0, 0.0), 150.0);
        assert_eq!(typing_step_delay_ms(0.1, 1.0), 140.0);
        assert_eq!(typing_step_delay_ms(0.5, 0.5), 55.0);
    }

    // --- reduced motion ---

    #[test]
    fn reduced_motion_shows_whole_text_at_once_without_cursor() {
        let next =
            transition_typewriter(&INITIAL_EMPTY_TYPEWRITER_STATE, sync_event(Some("Hello"), true));

        assert_eq!(
            next.state,
            TypewriterState::Done {
                attempts: 0,
                text: "Hello".to_owned(),
            }
        );
        assert_eq!(next.effect, TypewriterEffect::None);
        assert_eq!(
            view(&next.state),
            ("Hello".to_owned(), TypewriterCursor::None)
        );
    }

    #[test]
    fn turning_reduced_motion_on_while_typing_or_lingering_finishes_text_and_clears_timer() {
        let cases = [
            vec![sync_event(Some("Hi"), false), step(1)],
            vec![sync_event(Some("Hi"), false), step(1), step(1)],
        ];

        for events in cases {
            let current = run(&INITIAL_EMPTY_TYPEWRITER_STATE, events).state;
            let next = transition_typewriter(&current, sync_event(Some("Hi"), true));

            assert_eq!(next.effect, TypewriterEffect::Clear);
            assert_eq!(view(&next.state), ("Hi".to_owned(), TypewriterCursor::None));
        }
    }

    // --- disposal ---

    #[test]
    fn disposing_while_any_state_ends_every_later_event() {
        let cases = [
            (vec![sync_event(Some("Hi"), false)], TypewriterEffect::Clear),
            (
                vec![sync_event(Some("Hi"), false), step(1), step(1)],
                TypewriterEffect::Clear,
            ),
            (vec![], TypewriterEffect::None),
            (vec![sync_event(Some("Hi"), true)], TypewriterEffect::None),
        ];

        for (events, expected_effect) in cases {
            let current = run(&INITIAL_EMPTY_TYPEWRITER_STATE, events).state;
            let disposed = transition_typewriter(&current, DISPOSED_TYPEWRITER_EVENT);

            assert_eq!(disposed.state, DISPOSED_TYPEWRITER_STATE);
            assert_eq!(disposed.effect, expected_effect);

            for event in [
                sync_event(Some("Bye"), false),
                step(1),
                linger_ended(1),
                DISPOSED_TYPEWRITER_EVENT,
            ] {
                let next = transition_typewriter(&disposed.state, event);
                assert_eq!(next.state, disposed.state);
                assert_eq!(next.effect, TypewriterEffect::None);
            }
        }
    }
}
