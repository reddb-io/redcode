//! 1:1 port of `packages/app/src/composer/reasoning/actions.ts`.
//!
//! Headless composer reasoning views and command palette / slash command wiring
//! (`/reasoning` and `/intelligence`, Rule 6: no DOM/JSX).

use crate::composer::adapter::ComposerModelSelection;
use crate::composer::reasoning::state::{ComposerReasoning, ComposerReasoningSnapshot};
use crate::runtime::i18n::language::LanguageContext;
use crate::shell::commands::command::{CommandController, CommandOption};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type VoidCallback = Arc<dyn Fn() + Send + Sync>;
pub type ModelSelectionAccessor = Arc<dyn Fn() -> ComposerModelSelection + Send + Sync>;
pub type ReasoningSnapshotAccessor = Arc<dyn Fn() -> ComposerReasoningSnapshot + Send + Sync>;
pub type SettingsOpenFn = Arc<dyn Fn(&str) + Send + Sync>;
pub type DialogOpenFn = Arc<dyn Fn(ReasoningDialogRequest) + Send + Sync>;
pub type DialogLoaderFn = Arc<dyn Fn() -> BoxFuture<()> + Send + Sync>;

/// Headless dialog launch payload mirroring `DialogIntelligence` and `DialogReasoningMode`.
#[derive(Clone)]
pub enum ReasoningDialogRequest {
    Intelligence {
        session_id: Option<String>,
        model: ComposerModelSelection,
        on_setup: VoidCallback,
    },
    ReasoningMode {
        reasoning: Arc<Mutex<ComposerReasoning>>,
    },
}

/// Dependencies for [`create_composer_reasoning_actions`].
pub struct CreateComposerReasoningActionsInput {
    pub state: Arc<Mutex<ComposerReasoning>>,
    pub snapshot: ReasoningSnapshotAccessor,
    pub selection: ModelSelectionAccessor,
    pub open_dialog: DialogOpenFn,
    pub close_dialog: VoidCallback,
    pub open_settings: SettingsOpenFn,
    pub command: Arc<Mutex<CommandController>>,
    pub language: LanguageContext,
    /// Optional async loader hook mirroring dynamic `await import("./dialog")` for abort testing.
    pub load_dialog: Option<DialogLoaderFn>,
}

/// Composer reasoning actions and command registration handle mirroring `ComposerReasoningActions`.
#[derive(Clone)]
pub struct ComposerReasoningActions {
    state: Arc<Mutex<ComposerReasoning>>,
    snapshot: ReasoningSnapshotAccessor,
    selection: ModelSelectionAccessor,
    open_dialog: DialogOpenFn,
    close_dialog: VoidCallback,
    open_settings: SettingsOpenFn,
    command: Arc<Mutex<CommandController>>,
    load_dialog: Option<DialogLoaderFn>,
    aborted: Arc<AtomicBool>,
    registration_id: Arc<Mutex<Option<u64>>>,
}

impl ComposerReasoningActions {
    pub fn state(&self) -> &Arc<Mutex<ComposerReasoning>> {
        &self.state
    }

    pub fn snapshot(&self) -> ComposerReasoningSnapshot {
        (self.snapshot)()
    }

    pub fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }

    /// Opens the reasoning roles in Settings (`settings.open("models")`).
    pub fn setup(&self) {
        (self.open_settings)("models");
    }

    fn show_status_dialog(&self) -> bool {
        if self.is_aborted() {
            return false;
        }
        let session_id = (self.snapshot)().session_id;
        let model = (self.selection)();
        let close_dialog = Arc::clone(&self.close_dialog);
        let open_settings = Arc::clone(&self.open_settings);
        let on_setup: VoidCallback = Arc::new(move || {
            close_dialog();
            open_settings("models");
        });
        (self.open_dialog)(ReasoningDialogRequest::Intelligence {
            session_id,
            model,
            on_setup,
        });
        true
    }

    fn show_mode_dialog(&self) -> bool {
        if self.is_aborted() {
            return false;
        }
        (self.open_dialog)(ReasoningDialogRequest::ReasoningMode {
            reasoning: Arc::clone(&self.state),
        });
        true
    }

    /// Opens the session's S1 / S2 roles and evaluations.
    /// Returns `false` if disposed/aborted before the dialog module finishes loading.
    pub async fn status(&self) -> bool {
        if let Some(ref loader) = self.load_dialog {
            loader().await;
        }
        self.show_status_dialog()
    }

    /// Opens the session's reasoning mode picker.
    /// Returns `false` if disposed/aborted before the dialog module finishes loading.
    pub async fn mode(&self) -> bool {
        if let Some(ref loader) = self.load_dialog {
            loader().await;
        }
        self.show_mode_dialog()
    }

    /// Aborts any pending dialog opens and unregisters the `"composer-reasoning"` commands (`onCleanup`).
    pub fn dispose(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        let reg_id = self.registration_id.lock().unwrap().take();
        if let Some(id) = reg_id {
            self.command.lock().unwrap().unregister(id);
        }
    }
}

/// Creates composer reasoning views and registers `/reasoning` and `/intelligence` commands.
pub fn create_composer_reasoning_actions(
    input: CreateComposerReasoningActionsInput,
) -> ComposerReasoningActions {
    let actions = ComposerReasoningActions {
        state: input.state,
        snapshot: input.snapshot,
        selection: input.selection,
        open_dialog: input.open_dialog,
        close_dialog: input.close_dialog,
        open_settings: input.open_settings,
        command: Arc::clone(&input.command),
        load_dialog: input.load_dialog,
        aborted: Arc::new(AtomicBool::new(false)),
        registration_id: Arc::new(Mutex::new(None)),
    };

    let language = input.language;
    let actions_reg = actions.clone();
    let reg_id = input.command.lock().unwrap().register(
        Some("composer-reasoning".to_owned()),
        Arc::new(move || {
            let snapshot = actions_reg.snapshot();
            let unsupported = actions_reg.state.lock().unwrap().unsupported(&snapshot);

            let mode_actions = actions_reg.clone();
            let status_actions = actions_reg.clone();

            vec![
                CommandOption {
                    id: "reasoning.mode".to_owned(),
                    title: language.t("command.reasoning.mode", None),
                    description: Some(language.t("command.reasoning.mode.description", None)),
                    category: Some(language.t("command.category.session", None)),
                    slash: Some("reasoning".to_owned()),
                    disabled: Some(unsupported),
                    on_select: Some(Arc::new(move |_, _| {
                        let _ = mode_actions.show_mode_dialog();
                    })),
                    ..CommandOption::default()
                },
                CommandOption {
                    id: "reasoning.status".to_owned(),
                    title: language.t("command.reasoning.status", None),
                    description: Some(language.t("command.reasoning.status.description", None)),
                    category: Some(language.t("command.category.session", None)),
                    slash: Some("intelligence".to_owned()),
                    disabled: Some(unsupported),
                    on_select: Some(Arc::new(move |_, _| {
                        let _ = status_actions.show_status_dialog();
                    })),
                    ..CommandOption::default()
                },
            ]
        }),
    );

    *actions.registration_id.lock().unwrap() = Some(reg_id);
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::adapter::ComposerVariantSelection;
    use crate::composer::reasoning::state::create_composer_reasoning;
    use crate::shell::commands::command::CommandSource;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::Notify;

    fn test_model_selection() -> ComposerModelSelection {
        ComposerModelSelection {
            ready: Arc::new(|| true),
            current: Arc::new(|| None),
            variant: ComposerVariantSelection {
                current: Arc::new(|| None),
                list: Arc::new(Vec::new),
                set: Arc::new(|_| {}),
            },
            track_session_commit: None,
        }
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("command.reasoning.mode", "Reasoning mode"),
            ("command.reasoning.mode.description", "Switch reasoning mode"),
            ("command.reasoning.status", "Intelligence status"),
            (
                "command.reasoning.status.description",
                "Inspect S1 and S2 roles",
            ),
            ("command.category.session", "Session"),
        ]);
        lang
    }

    #[tokio::test]
    async fn registers_commands_opens_dialogs_and_routes_setup_to_models() {
        let state = Arc::new(Mutex::new(create_composer_reasoning()));
        let snapshot = Arc::new(Mutex::new(ComposerReasoningSnapshot {
            session_id: Some("ses_123".to_owned()),
            ..Default::default()
        }));
        let snap_ref = Arc::clone(&snapshot);

        let opened = Arc::new(Mutex::new(Vec::<String>::new()));
        let opened_cb = Arc::clone(&opened);
        let captured_setup = Arc::new(Mutex::new(None::<VoidCallback>));
        let setup_slot = Arc::clone(&captured_setup);
        let closed_count = Arc::new(AtomicUsize::new(0));
        let closed_cb = Arc::clone(&closed_count);
        let settings_pages = Arc::new(Mutex::new(Vec::<String>::new()));
        let settings_cb = Arc::clone(&settings_pages);
        let command = Arc::new(Mutex::new(CommandController::new()));

        let actions = create_composer_reasoning_actions(CreateComposerReasoningActionsInput {
            state,
            snapshot: Arc::new(move || snap_ref.lock().unwrap().clone()),
            selection: Arc::new(test_model_selection),
            open_dialog: Arc::new(move |req| match req {
                ReasoningDialogRequest::Intelligence {
                    session_id,
                    on_setup,
                    ..
                } => {
                    opened_cb
                        .lock()
                        .unwrap()
                        .push(format!("intelligence:{}", session_id.unwrap_or_default()));
                    *setup_slot.lock().unwrap() = Some(on_setup);
                }
                ReasoningDialogRequest::ReasoningMode { .. } => {
                    opened_cb.lock().unwrap().push("mode".to_owned());
                }
            }),
            close_dialog: Arc::new(move || {
                closed_cb.fetch_add(1, Ordering::SeqCst);
            }),
            open_settings: Arc::new(move |page| {
                settings_cb.lock().unwrap().push(page.to_owned());
            }),
            command: Arc::clone(&command),
            language: test_language(),
            load_dialog: None,
        });

        // Registered options carry expected slash names and enabled state.
        let opts = command.lock().unwrap().options();
        assert_eq!(opts.len(), 2);
        assert_eq!(opts[0].id, "reasoning.mode");
        assert_eq!(opts[0].slash.as_deref(), Some("reasoning"));
        assert_eq!(opts[0].disabled, Some(false));
        assert_eq!(opts[1].id, "reasoning.status");
        assert_eq!(opts[1].slash.as_deref(), Some("intelligence"));
        assert_eq!(opts[1].disabled, Some(false));

        // Triggering via commands opens the corresponding dialogs.
        assert!(
            command
                .lock()
                .unwrap()
                .trigger("reasoning.mode", Some(CommandSource::Slash), None)
        );
        assert!(actions.status().await);
        assert_eq!(
            *opened.lock().unwrap(),
            vec!["mode", "intelligence:ses_123"]
        );

        // `on_setup` closes the dialog and opens Settings > models.
        let on_setup = captured_setup.lock().unwrap().take().unwrap();
        on_setup();
        assert_eq!(closed_count.load(Ordering::SeqCst), 1);
        assert_eq!(*settings_pages.lock().unwrap(), vec!["models"]);

        // 404 status disables both commands.
        snapshot.lock().unwrap().session_error_status = Some(404);
        let disabled_opts = command.lock().unwrap().options();
        assert!(disabled_opts.iter().all(|o| o.disabled == Some(true)));

        // Disposing unregisters commands and prevents future dialog opens.
        actions.dispose();
        assert!(command.lock().unwrap().options().is_empty());
        assert!(!actions.mode().await);
        assert!(!actions.status().await);
    }

    #[tokio::test]
    async fn abort_during_async_dialog_load_skips_opening_dialog() {
        let gate = Arc::new(Notify::new());
        let gate_loader = Arc::clone(&gate);
        let opened = Arc::new(AtomicUsize::new(0));
        let opened_cb = Arc::clone(&opened);

        let actions = create_composer_reasoning_actions(CreateComposerReasoningActionsInput {
            state: Arc::new(Mutex::new(create_composer_reasoning())),
            snapshot: Arc::new(ComposerReasoningSnapshot::default),
            selection: Arc::new(test_model_selection),
            open_dialog: Arc::new(move |_| {
                opened_cb.fetch_add(1, Ordering::SeqCst);
            }),
            close_dialog: Arc::new(|| {}),
            open_settings: Arc::new(|_| {}),
            command: Arc::new(Mutex::new(CommandController::new())),
            language: test_language(),
            load_dialog: Some(Arc::new(move || {
                let g = Arc::clone(&gate_loader);
                Box::pin(async move {
                    g.notified().await;
                })
            })),
        });

        let task_actions = actions.clone();
        let handle = tokio::spawn(async move { task_actions.status().await });
        tokio::task::yield_now().await;

        actions.dispose();
        gate.notify_one();

        assert!(!handle.await.unwrap());
        assert_eq!(opened.load(Ordering::SeqCst), 0);
    }
}
