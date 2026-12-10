//! 1:1 port of `packages/app/src/composer/reload-machine.ts`.

use serde_json::Value;

/// One server-wide configuration reload at a time. Late results are fenced by their attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigReloadState {
    Idle { issued: u64 },
    Reloading { attempt: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfigReloadEvent {
    ReloadRequested,
    ReloadSucceeded { attempt: u64 },
    ReloadFailed { attempt: u64, cause: Value },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConfigReloadEffect {
    ReloadRun { attempt: u64 },
    ToastPendingShow,
    ToastPendingDismiss,
    ToastSucceeded,
    ToastFailed { cause: Value },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigReloadTransition {
    pub state: ConfigReloadState,
    pub effects: Vec<ConfigReloadEffect>,
}

pub fn create_config_reload_state() -> ConfigReloadState {
    ConfigReloadState::Idle { issued: 0 }
}

pub fn transition_config_reload(
    state: ConfigReloadState,
    event: ConfigReloadEvent,
) -> ConfigReloadTransition {
    match event {
        ConfigReloadEvent::ReloadRequested => match state {
            ConfigReloadState::Reloading { .. } => ConfigReloadTransition {
                state,
                effects: Vec::new(),
            },
            ConfigReloadState::Idle { issued } => {
                let attempt = issued + 1;
                ConfigReloadTransition {
                    state: ConfigReloadState::Reloading { attempt },
                    effects: vec![
                        ConfigReloadEffect::ToastPendingShow,
                        ConfigReloadEffect::ReloadRun { attempt },
                    ],
                }
            }
        },
        ConfigReloadEvent::ReloadSucceeded { attempt } => match state {
            ConfigReloadState::Reloading { attempt: active } if active == attempt => {
                ConfigReloadTransition {
                    state: ConfigReloadState::Idle { issued: active },
                    effects: vec![
                        ConfigReloadEffect::ToastPendingDismiss,
                        ConfigReloadEffect::ToastSucceeded,
                    ],
                }
            }
            _ => ConfigReloadTransition {
                state,
                effects: Vec::new(),
            },
        },
        ConfigReloadEvent::ReloadFailed { attempt, cause } => match state {
            ConfigReloadState::Reloading { attempt: active } if active == attempt => {
                ConfigReloadTransition {
                    state: ConfigReloadState::Idle { issued: active },
                    effects: vec![
                        ConfigReloadEffect::ToastPendingDismiss,
                        ConfigReloadEffect::ToastFailed { cause },
                    ],
                }
            }
            _ => ConfigReloadTransition {
                state,
                effects: Vec::new(),
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn coalesces_repeated_requests_while_a_reload_is_running() {
        let started = transition_config_reload(
            create_config_reload_state(),
            ConfigReloadEvent::ReloadRequested,
        );
        let repeated =
            transition_config_reload(started.state, ConfigReloadEvent::ReloadRequested);

        assert_eq!(
            started.effects,
            vec![
                ConfigReloadEffect::ToastPendingShow,
                ConfigReloadEffect::ReloadRun { attempt: 1 },
            ]
        );
        assert_eq!(repeated.state, started.state);
        assert!(repeated.effects.is_empty());
    }

    #[test]
    fn ignores_stale_completion_and_reports_the_active_result_once() {
        let started = transition_config_reload(
            create_config_reload_state(),
            ConfigReloadEvent::ReloadRequested,
        );
        let stale = transition_config_reload(
            started.state,
            ConfigReloadEvent::ReloadSucceeded { attempt: 0 },
        );
        let failed = transition_config_reload(
            stale.state,
            ConfigReloadEvent::ReloadFailed {
                attempt: 1,
                cause: json!("offline"),
            },
        );

        assert!(stale.effects.is_empty());
        assert_eq!(failed.state, ConfigReloadState::Idle { issued: 1 });
        assert_eq!(
            failed.effects,
            vec![
                ConfigReloadEffect::ToastPendingDismiss,
                ConfigReloadEffect::ToastFailed {
                    cause: json!("offline")
                },
            ]
        );
    }
}
