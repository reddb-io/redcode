//! 1:1 port of `packages/app/src/settings/workspaces/controller.ts`.

use crate::runtime::react::language::SharedLanguage;
use crate::runtime::react::source::SharedSource;
use crate::runtime::server::types::Project;
use crate::schema::session;
use crate::settings::state::{SettingsState, settings_state};
use crate::shell::notifications::toast::{AppToastOptions, ToastVariant};
use crate::workspaces::path_key::path_key;
use crate::workspaces::paths::WorkspaceDeleteInspection;
use serde::{Deserialize, Serialize};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

pub const WORKSPACE_REMOVE_ANIMATION_MS: u64 = 150;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Error returned by workspace inspection/removal actions (`Error` vs unknown thrown value).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceActionError {
    Message(String),
    Unknown,
}

impl From<String> for WorkspaceActionError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<&str> for WorkspaceActionError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_owned())
    }
}

/// One workspace row managed in Settings > Workspaces (`Workspace` from `workspaces.tsx`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Workspace {
    pub directory: String,
    pub project: Project,
}

/// Preflight inspection response returned by [`WorkspaceContext::inspect`].
#[derive(Clone, Debug, PartialEq)]
pub struct WorkspaceInspectionOutcome {
    pub result: WorkspaceDeleteInspection,
    pub sessions: Vec<session::Info>,
}

pub type WorkspaceInspectFn = Arc<
    dyn Fn(&Workspace) -> BoxFuture<Result<WorkspaceInspectionOutcome, WorkspaceActionError>>
        + Send
        + Sync,
>;
pub type WorkspaceRemoveFn =
    Arc<dyn Fn(&Workspace, bool) -> BoxFuture<Result<(), WorkspaceActionError>> + Send + Sync>;
pub type WorkspaceCompleteFn =
    Arc<dyn Fn(&Workspace) -> BoxFuture<Result<(), WorkspaceActionError>> + Send + Sync>;

/// Captured execution context for one workspace deletion transaction (`WorkspaceContext`).
#[derive(Clone)]
pub struct WorkspaceContext {
    pub inspect: WorkspaceInspectFn,
    pub remove: WorkspaceRemoveFn,
    pub complete: WorkspaceCompleteFn,
}

impl PartialEq for WorkspaceContext {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(
            Arc::as_ptr(&self.inspect).cast::<()>(),
            Arc::as_ptr(&other.inspect).cast::<()>(),
        ) && std::ptr::addr_eq(
            Arc::as_ptr(&self.remove).cast::<()>(),
            Arc::as_ptr(&other.remove).cast::<()>(),
        ) && std::ptr::addr_eq(
            Arc::as_ptr(&self.complete).cast::<()>(),
            Arc::as_ptr(&other.complete).cast::<()>(),
        )
    }
}

/// Snapshot owned by [`WorkspacesServices::snapshot`].
#[derive(Clone)]
pub struct WorkspacesSnapshot {
    pub language: SharedLanguage,
    pub inventory: Vec<Project>,
    pub sessions: Vec<session::Info>,
    pub project_id: Option<String>,
    pub reset: u64,
    pub pending: bool,
    pub error: bool,
    pub session_pending: bool,
    pub session_error: bool,
    pub session_placeholder: bool,
}

pub type WorkspaceCaptureFn = Arc<dyn Fn() -> WorkspaceContext + Send + Sync>;
pub type WorkspaceNotifyFn = Arc<dyn Fn(AppToastOptions) + Send + Sync>;

/// Service bundle consumed by [`create_workspaces_controller`] (`WorkspacesServices`).
#[derive(Clone)]
pub struct WorkspacesServices {
    pub snapshot: Arc<dyn SharedSource<WorkspacesSnapshot>>,
    pub capture: WorkspaceCaptureFn,
    pub notify: WorkspaceNotifyFn,
}

/// Confirmation mode (`"single" | "all" | "empty"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceConfirmationKind {
    Single,
    All,
    Empty,
}

/// Active confirmation payload (`WorkspaceConfirmation`).
#[derive(Clone, PartialEq)]
pub struct WorkspaceConfirmation {
    pub kind: WorkspaceConfirmationKind,
    pub inventory: Vec<Workspace>,
    pub context: WorkspaceContext,
}

/// Transaction lifecycle state (`"confirm" | "running"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceTransaction {
    Confirm,
    Running,
}

/// Reactive state owned by [`WorkspacesController`].
#[derive(Clone, PartialEq)]
pub struct WorkspacesControllerState {
    pub project: String,
    pub transaction: Option<WorkspaceTransaction>,
    pub deleting: Vec<String>,
    pub removing: Vec<String>,
    pub confirmation: Option<WorkspaceConfirmation>,
}

impl Default for WorkspacesControllerState {
    fn default() -> Self {
        Self {
            project: "all".to_owned(),
            transaction: None,
            deleting: Vec::new(),
            removing: Vec::new(),
            confirmation: None,
        }
    }
}

/// Headless workspaces settings controller returned by [`create_workspaces_controller`].
#[derive(Clone)]
pub struct WorkspacesController {
    services: WorkspacesServices,
    state: SettingsState<WorkspacesControllerState>,
}

impl WorkspacesController {
    pub fn source(&self) -> &SettingsState<WorkspacesControllerState> {
        &self.state
    }

    pub fn update(&self, patch: impl FnOnce(&mut WorkspacesControllerState)) {
        self.state.update(patch);
    }

    fn language(&self) -> SharedLanguage {
        self.services.snapshot.get_snapshot().language
    }

    pub fn inspection_messages(&self, result: WorkspaceDeleteInspection) -> Vec<String> {
        let language = self.language();
        let mut messages = Vec::new();
        if result.linked {
            messages.push(language.t("settings.workspaces.delete.blocked.linked", None));
        }
        if result.dirty {
            messages.push(language.t("workspace.status.dirty", None));
        }
        messages
    }

    fn notify_failure(&self, error: &WorkspaceActionError) {
        let language = self.language();
        let description = match error {
            WorkspaceActionError::Message(message) => message.clone(),
            WorkspaceActionError::Unknown => language.t("common.requestFailed", None),
        };
        (self.services.notify)(AppToastOptions {
            variant: Some(ToastVariant::Error),
            title: Some(language.t("workspace.delete.failed.title", None)),
            description: Some(description),
            ..AppToastOptions::default()
        });
    }

    pub fn confirm(&self, kind: WorkspaceConfirmationKind, inventory: Vec<Workspace>) {
        if self.state.get_snapshot().transaction.is_some() || inventory.is_empty() {
            return;
        }
        let context = (self.services.capture)();
        self.state.update(|draft| {
            draft.transaction = Some(WorkspaceTransaction::Confirm);
            draft.confirmation = Some(WorkspaceConfirmation {
                kind,
                inventory,
                context,
            });
        });
    }

    pub fn cancel(&self) {
        if self.state.get_snapshot().transaction == Some(WorkspaceTransaction::Confirm) {
            self.state.update(|draft| {
                draft.transaction = None;
                draft.confirmation = None;
            });
        }
    }

    async fn remove_one_inner(
        &self,
        workspace: &Workspace,
        force: bool,
        context: &WorkspaceContext,
        key: &str,
    ) -> Result<(), WorkspaceActionError> {
        let preflight = (context.inspect)(workspace).await?;
        if !force
            && (preflight.result.active || preflight.result.linked || preflight.result.dirty)
        {
            let language = self.language();
            let description = if preflight.result.active {
                Some(language.t("settings.workspaces.delete.blocked.active", None))
            } else {
                self.inspection_messages(preflight.result).into_iter().next()
            };
            (self.services.notify)(AppToastOptions {
                variant: Some(ToastVariant::Error),
                title: Some(language.t("workspace.delete.failed.title", None)),
                description,
                ..AppToastOptions::default()
            });
            return Ok(());
        }

        if let Err(error) = (context.remove)(workspace, force).await {
            self.notify_failure(&error);
            return Ok(());
        }

        let key_owned = key.to_owned();
        self.state.update(|draft| {
            draft.removing.push(key_owned);
        });
        tokio::time::sleep(Duration::from_millis(WORKSPACE_REMOVE_ANIMATION_MS)).await;
        (context.complete)(workspace).await?;
        Ok(())
    }

    async fn remove_one(
        &self,
        workspace: &Workspace,
        force: bool,
        context: &WorkspaceContext,
    ) -> Result<(), WorkspaceActionError> {
        let key = path_key(&workspace.directory);
        let key_insert = key.clone();
        self.state.update(|draft| {
            draft.deleting.push(key_insert);
        });

        let outcome = self.remove_one_inner(workspace, force, context, &key).await;

        self.state.update(|draft| {
            draft.deleting.retain(|item| item != &key);
            draft.removing.retain(|item| item != &key);
        });

        outcome
    }

    pub async fn remove(&self) {
        let current = self.state.get_snapshot();
        let Some(confirmation) = current.confirmation else {
            return;
        };
        if current.transaction != Some(WorkspaceTransaction::Confirm) {
            return;
        }

        self.state.update(|draft| {
            draft.transaction = Some(WorkspaceTransaction::Running);
            draft.confirmation = None;
        });

        let force = confirmation.kind == WorkspaceConfirmationKind::Single;
        for workspace in &confirmation.inventory {
            if let Err(error) = self
                .remove_one(workspace, force, &confirmation.context)
                .await
            {
                self.notify_failure(&error);
                break;
            }
        }

        self.state.update(|draft| {
            draft.transaction = None;
        });
    }
}

pub fn create_workspaces_controller(services: WorkspacesServices) -> WorkspacesController {
    WorkspacesController {
        services,
        state: settings_state(WorkspacesControllerState::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::react::language::shared_language;
    use crate::runtime::react::source::shared_source;
    use std::sync::Mutex;

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("settings.workspaces.delete.blocked.active", "Workspace is active"),
            ("settings.workspaces.delete.blocked.linked", "Workspace has active sessions"),
            ("workspace.status.dirty", "Workspace has uncommitted changes"),
            ("workspace.delete.failed.title", "Failed to delete workspace"),
            ("common.requestFailed", "Request failed"),
        ]);
        lang
    }

    fn make_workspace(dir: &str) -> Workspace {
        Workspace {
            directory: dir.to_owned(),
            project: Project {
                id: "proj_1".to_owned(),
                worktree: "/repo".to_owned(),
                ..Project::default()
            },
        }
    }

    fn make_snapshot(lang: &LanguageContext) -> Arc<dyn SharedSource<WorkspacesSnapshot>> {
        let snap = WorkspacesSnapshot {
            language: shared_language(lang),
            inventory: Vec::new(),
            sessions: Vec::new(),
            project_id: None,
            reset: 0,
            pending: false,
            error: false,
            session_pending: false,
            session_error: false,
            session_placeholder: false,
        };
        Arc::new(shared_source(move || snap.clone()))
    }

    #[test]
    fn formats_inspection_messages_and_manages_confirm_cancel_lifecycle() {
        let lang = test_language();
        let captured = Arc::new(Mutex::new(0usize));
        let captured_cb = Arc::clone(&captured);

        let controller = create_workspaces_controller(WorkspacesServices {
            snapshot: make_snapshot(&lang),
            capture: Arc::new(move || {
                *captured_cb.lock().unwrap() += 1;
                WorkspaceContext {
                    inspect: Arc::new(|_| {
                        Box::pin(async {
                            Ok(WorkspaceInspectionOutcome {
                                result: WorkspaceDeleteInspection {
                                    active: false,
                                    linked: false,
                                    dirty: false,
                                },
                                sessions: Vec::new(),
                            })
                        })
                    }),
                    remove: Arc::new(|_, _| Box::pin(async { Ok(()) })),
                    complete: Arc::new(|_| Box::pin(async { Ok(()) })),
                }
            }),
            notify: Arc::new(|_| {}),
        });

        assert_eq!(controller.source().get_snapshot().project, "all");
        assert_eq!(
            controller.inspection_messages(WorkspaceDeleteInspection {
                active: false,
                linked: true,
                dirty: true,
            }),
            vec![
                "Workspace has active sessions".to_owned(),
                "Workspace has uncommitted changes".to_owned(),
            ]
        );

        // Empty inventory is ignored.
        controller.confirm(WorkspaceConfirmationKind::Empty, Vec::new());
        assert_eq!(controller.source().get_snapshot().transaction, None);
        assert_eq!(*captured.lock().unwrap(), 0);

        // Valid confirm captures context once; second confirm while open is ignored.
        controller.confirm(
            WorkspaceConfirmationKind::Single,
            vec![make_workspace("/repo-wt-1")],
        );
        assert_eq!(
            controller.source().get_snapshot().transaction,
            Some(WorkspaceTransaction::Confirm)
        );
        controller.confirm(
            WorkspaceConfirmationKind::All,
            vec![make_workspace("/repo-wt-2")],
        );
        assert_eq!(*captured.lock().unwrap(), 1);

        controller.cancel();
        assert_eq!(controller.source().get_snapshot().transaction, None);
        assert!(controller.source().get_snapshot().confirmation.is_none());
    }

    #[tokio::test]
    async fn removes_workspaces_sequentially_respecting_force_preflight_and_errors() {
        let lang = test_language();
        let events = Arc::new(Mutex::new(Vec::<String>::new()));
        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));

        let events_inspect = Arc::clone(&events);
        let events_remove = Arc::clone(&events);
        let events_complete = Arc::clone(&events);
        let toasts_cb = Arc::clone(&toasts);

        let controller = create_workspaces_controller(WorkspacesServices {
            snapshot: make_snapshot(&lang),
            capture: Arc::new(move || {
                let ev_i = Arc::clone(&events_inspect);
                let ev_r = Arc::clone(&events_remove);
                let ev_c = Arc::clone(&events_complete);
                WorkspaceContext {
                    inspect: Arc::new(move |ws| {
                        let dir = ws.directory.clone();
                        ev_i.lock().unwrap().push(format!("inspect:{dir}"));
                        Box::pin(async move {
                            let dirty = dir.ends_with("blocked");
                            Ok(WorkspaceInspectionOutcome {
                                result: WorkspaceDeleteInspection {
                                    active: false,
                                    linked: false,
                                    dirty,
                                },
                                sessions: Vec::new(),
                            })
                        })
                    }),
                    remove: Arc::new(move |ws, force| {
                        let dir = ws.directory.clone();
                        ev_r.lock().unwrap().push(format!("remove:{dir}:{force}"));
                        Box::pin(async move {
                            if dir.ends_with("fail") {
                                Err(WorkspaceActionError::Unknown)
                            } else {
                                Ok(())
                            }
                        })
                    }),
                    complete: Arc::new(move |ws| {
                        let dir = ws.directory.clone();
                        ev_c.lock().unwrap().push(format!("complete:{dir}"));
                        Box::pin(async { Ok(()) })
                    }),
                }
            }),
            notify: Arc::new(move |toast| toasts_cb.lock().unwrap().push(toast)),
        });

        // Batch removal (`All`) has force=false: blocked workspace notifies and skips remove;
        // failed remove notifies with fallback and continues to next workspace.
        controller.confirm(
            WorkspaceConfirmationKind::All,
            vec![
                make_workspace("/wt/blocked"),
                make_workspace("/wt/fail"),
                make_workspace("/wt/ok"),
            ],
        );
        controller.remove().await;

        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "inspect:/wt/blocked",
                "inspect:/wt/fail",
                "remove:/wt/fail:false",
                "inspect:/wt/ok",
                "remove:/wt/ok:false",
                "complete:/wt/ok",
            ]
        );
        let snapshot = controller.source().get_snapshot();
        assert_eq!(snapshot.transaction, None);
        assert!(snapshot.deleting.is_empty());
        assert!(snapshot.removing.is_empty());

        {
            let recorded_toasts = toasts.lock().unwrap();
            assert_eq!(recorded_toasts.len(), 2);
            assert_eq!(recorded_toasts[0].variant, Some(ToastVariant::Error));
            assert_eq!(
                recorded_toasts[0].description.as_deref(),
                Some("Workspace has uncommitted changes")
            );
            assert_eq!(
                recorded_toasts[1].description.as_deref(),
                Some("Request failed")
            );
        }

        // Single removal uses force=true even when workspace is dirty.
        events.lock().unwrap().clear();
        controller.confirm(
            WorkspaceConfirmationKind::Single,
            vec![make_workspace("/wt/blocked")],
        );
        controller.remove().await;
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "inspect:/wt/blocked",
                "remove:/wt/blocked:true",
                "complete:/wt/blocked",
            ]
        );
    }
}
