//! 1:1 port of `packages/app/src/settings/general/behavior.ts`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOption {
    pub path: String,
    pub name: String,
    pub acceptable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSelectOption {
    pub id: String,
    pub value: String,
    pub name: String,
    pub terminal_only: bool,
}

pub fn create_shell_options(
    shells: &[ShellOption],
    current: Option<&str>,
) -> Vec<ShellSelectOption> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for shell in shells {
        *counts.entry(shell.name.as_str()).or_insert(0) += 1;
    }

    let mut options = Vec::with_capacity(shells.len() + 2);
    options.push(ShellSelectOption {
        id: "auto".to_string(),
        value: String::new(),
        name: String::new(),
        terminal_only: false,
    });

    for shell in shells {
        let ambiguous = counts.get(shell.name.as_str()).copied().unwrap_or(0) > 1;
        let name = if ambiguous {
            shell.path.clone()
        } else {
            shell.name.clone()
        };
        let value = if ambiguous {
            shell.path.clone()
        } else {
            shell.name.clone()
        };
        options.push(ShellSelectOption {
            id: shell.path.clone(),
            value,
            name,
            terminal_only: !shell.acceptable,
        });
    }

    if let Some(current) = current
        && !current.is_empty()
        && !options.iter().any(|option| option.value == current)
    {
        options.push(ShellSelectOption {
            id: current.to_string(),
            value: current.to_string(),
            name: current.to_string(),
            terminal_only: false,
        });
    }

    options
}

pub type CleanupFn = Box<dyn FnOnce() + Send>;
pub type SoundPlayerFn =
    Arc<dyn Fn(Option<String>) -> Pin<Box<dyn Future<Output = Option<CleanupFn>> + Send>> + Send + Sync>;

struct SoundPreviewState {
    cleanup: Option<CleanupFn>,
    timer: Option<JoinHandle<()>>,
    run: u64,
}

pub struct SoundPreviewController {
    player: SoundPlayerFn,
    debounce_ms: u64,
    state: Arc<Mutex<SoundPreviewState>>,
}

impl SoundPreviewController {
    pub fn stop(&self) {
        let (cleanup, timer) = {
            let mut state = self.state.lock().unwrap();
            state.run += 1;
            (state.cleanup.take(), state.timer.take())
        };
        if let Some(handle) = timer {
            handle.abort();
        }
        if let Some(cleanup_fn) = cleanup {
            cleanup_fn();
        }
    }

    pub fn play(&self, id: Option<String>) {
        self.stop();

        let Some(id) = id.filter(|v| !v.is_empty()) else {
            return;
        };

        let current = {
            let mut state = self.state.lock().unwrap();
            state.run += 1;
            state.run
        };

        let state = Arc::clone(&self.state);
        let player = Arc::clone(&self.player);
        let delay = self.debounce_ms;

        let handle = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(delay)).await;
            {
                let mut guard = state.lock().unwrap();
                if guard.run != current {
                    return;
                }
                guard.timer = None;
            }
            let next = player(Some(id)).await;
            let stale_cleanup = {
                let mut guard = state.lock().unwrap();
                if guard.run == current {
                    guard.cleanup = next;
                    None
                } else {
                    next
                }
            };
            if let Some(cleanup_fn) = stale_cleanup {
                cleanup_fn();
            }
        });

        let mut guard = self.state.lock().unwrap();
        if guard.run == current {
            guard.timer = Some(handle);
        } else {
            handle.abort();
        }
    }
}

pub fn create_sound_preview_controller<F, Fut>(player: F) -> SoundPreviewController
where
    F: Fn(Option<String>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Option<CleanupFn>> + Send + 'static,
{
    create_sound_preview_controller_with_delay(player, 100)
}

pub fn create_sound_preview_controller_with_delay<F, Fut>(
    player: F,
    debounce_ms: u64,
) -> SoundPreviewController
where
    F: Fn(Option<String>) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Option<CleanupFn>> + Send + 'static,
{
    SoundPreviewController {
        player: Arc::new(move |id| Box::pin(player(id))),
        debounce_ms,
        state: Arc::new(Mutex::new(SoundPreviewState {
            cleanup: None,
            timer: None,
            run: 0,
        })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_shell_names_and_preserves_an_unavailable_configured_shell() {
        let shells = vec![
            ShellOption {
                path: "/bin/bash".to_string(),
                name: "bash".to_string(),
                acceptable: true,
            },
            ShellOption {
                path: "/opt/bash".to_string(),
                name: "bash".to_string(),
                acceptable: false,
            },
            ShellOption {
                path: "/bin/zsh".to_string(),
                name: "zsh".to_string(),
                acceptable: true,
            },
        ];

        assert_eq!(
            create_shell_options(&shells, Some("fish")),
            vec![
                ShellSelectOption {
                    id: "auto".to_string(),
                    value: String::new(),
                    name: String::new(),
                    terminal_only: false,
                },
                ShellSelectOption {
                    id: "/bin/bash".to_string(),
                    value: "/bin/bash".to_string(),
                    name: "/bin/bash".to_string(),
                    terminal_only: false,
                },
                ShellSelectOption {
                    id: "/opt/bash".to_string(),
                    value: "/opt/bash".to_string(),
                    name: "/opt/bash".to_string(),
                    terminal_only: true,
                },
                ShellSelectOption {
                    id: "/bin/zsh".to_string(),
                    value: "zsh".to_string(),
                    name: "zsh".to_string(),
                    terminal_only: false,
                },
                ShellSelectOption {
                    id: "fish".to_string(),
                    value: "fish".to_string(),
                    name: "fish".to_string(),
                    terminal_only: false,
                },
            ]
        );
    }

    #[tokio::test]
    async fn debounces_previews_and_stops_audio_when_its_owner_releases_the_preview() {
        let played = Arc::new(Mutex::new(Vec::<String>::new()));
        let stopped = Arc::new(Mutex::new(Vec::<String>::new()));

        let played_cb = Arc::clone(&played);
        let stopped_cb = Arc::clone(&stopped);

        let preview = create_sound_preview_controller_with_delay(
            move |id: Option<String>| {
                let played_cb = Arc::clone(&played_cb);
                let stopped_cb = Arc::clone(&stopped_cb);
                async move {
                    let key = id.unwrap_or_default();
                    played_cb.lock().unwrap().push(key.clone());
                    let cleanup: CleanupFn = Box::new(move || {
                        stopped_cb.lock().unwrap().push(key);
                    });
                    Some(cleanup)
                }
            },
            100,
        );

        preview.play(Some("first".to_string()));
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert!(played.lock().unwrap().is_empty());

        preview.play(Some("second".to_string()));
        tokio::time::sleep(Duration::from_millis(180)).await;
        assert_eq!(*played.lock().unwrap(), vec!["second"]);

        preview.stop();
        assert_eq!(*stopped.lock().unwrap(), vec!["second"]);
    }
}
