//! 1:1 port of `packages/app/src/settings/workspaces/project-model.ts`.

use crate::runtime::server::persistence::{ProjectCommandsMeta, ProjectIconMeta};
use crate::settings::state::{SettingsState, settings_state};
use crate::settings::workspaces::project_actions::{ProjectActionError, ProjectPatch};
use crate::shell::state::layout::LocalProject;
use crate::util::path::get_filename;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type PersistProjectFn =
    Arc<dyn Fn(ProjectPatch) -> BoxFuture<Result<(), ProjectActionError>> + Send + Sync>;
pub type NotifyProjectErrorFn = Arc<dyn Fn(ProjectActionError) + Send + Sync>;
pub type IconInputTriggerFn = Arc<dyn Fn() + Send + Sync>;

type CompleteFn = Box<dyn FnOnce() + Send>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditProjectState {
    pub name: String,
    pub color: Option<String>,
    pub icon_override: Option<String>,
    pub startup: String,
    pub drag_over: bool,
    pub icon_hover: bool,
    pub saving: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectImageFile {
    pub mime_type: String,
    pub data_url: String,
}

pub struct EditProjectProps {
    pub project: LocalProject,
    pub persist: PersistProjectFn,
    pub notify: NotifyProjectErrorFn,
}

#[derive(Clone, Debug)]
struct SavedValues {
    name: String,
    startup: String,
    color: Option<String>,
    icon_override: Option<String>,
}

struct QueuedWrite {
    patch: ProjectPatch,
    complete: CompleteFn,
}

fn project_name(project: &LocalProject) -> Option<String> {
    project
        .project
        .as_ref()
        .and_then(|p| p.name.clone())
        .filter(|name| !name.is_empty())
}

fn project_icon(project: &LocalProject) -> Option<ProjectIconMeta> {
    project
        .project
        .as_ref()
        .and_then(|p| p.extra.get("icon"))
        .and_then(|v| serde_json::from_value::<ProjectIconMeta>(v.clone()).ok())
}

fn project_commands(project: &LocalProject) -> Option<ProjectCommandsMeta> {
    project
        .project
        .as_ref()
        .and_then(|p| p.extra.get("commands"))
        .and_then(|v| serde_json::from_value::<ProjectCommandsMeta>(v.clone()).ok())
}

struct EditProjectInner {
    project: LocalProject,
    state: SettingsState<EditProjectState>,
    saved: Mutex<SavedValues>,
    persist: PersistProjectFn,
    notify: NotifyProjectErrorFn,
    icon_trigger: Mutex<Option<IconInputTriggerFn>>,
    pending: Mutex<VecDeque<QueuedWrite>>,
    draining: AtomicBool,
    drain_lock: tokio::sync::Mutex<()>,
}

impl EditProjectInner {
    fn folder_name(&self) -> String {
        get_filename(Some(&self.project.worktree))
    }

    fn default_name(&self) -> String {
        project_name(&self.project).unwrap_or_else(|| self.folder_name())
    }

    async fn drain_queue(self: Arc<Self>) {
        let _guard = self.drain_lock.lock().await;
        loop {
            let next = {
                let mut queue = self.pending.lock().unwrap();
                match queue.pop_front() {
                    Some(item) => item,
                    None => {
                        self.draining.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            };

            match (self.persist)(next.patch).await {
                Ok(()) => (next.complete)(),
                Err(err) => (self.notify)(err),
            }

            self.state.update(|s| {
                s.saving = s.saving.saturating_sub(1);
            });
        }
    }

    fn enqueue(self: &Arc<Self>, patch: ProjectPatch, complete: CompleteFn) {
        self.state.update(|s| {
            s.saving += 1;
        });
        self.pending
            .lock()
            .unwrap()
            .push_back(QueuedWrite { patch, complete });

        if let Ok(handle) = tokio::runtime::Handle::try_current()
            && !self.draining.swap(true, Ordering::SeqCst)
        {
            let inner = Arc::clone(self);
            handle.spawn(async move {
                inner.drain_queue().await;
            });
        }
    }
}

/// Controller returned by [`create_edit_project_model`].
#[derive(Clone)]
pub struct EditProjectModel {
    inner: Arc<EditProjectInner>,
}

impl EditProjectModel {
    pub fn source(&self) -> &SettingsState<EditProjectState> {
        &self.inner.state
    }

    pub fn update(&self, patch: impl FnOnce(&mut EditProjectState)) {
        self.inner.state.update(patch);
    }

    pub fn folder_name(&self) -> String {
        self.inner.folder_name()
    }

    pub fn default_name(&self) -> String {
        self.inner.default_name()
    }

    pub fn save_name(&self) {
        let snap = self.inner.state.get_snapshot();
        let trimmed = snap.name.trim();
        let value = if trimmed == self.folder_name() {
            String::new()
        } else {
            trimmed.to_owned()
        };

        // A pending write can change the saved value, so reverting to it must still be queued.
        let unchanged = snap.saving == 0 && value == self.inner.saved.lock().unwrap().name;
        if unchanged {
            return;
        }

        let inner = Arc::clone(&self.inner);
        let value_for_saved = value.clone();
        self.inner.enqueue(
            ProjectPatch {
                name: Some(value),
                icon: None,
                commands: None,
            },
            Box::new(move || {
                inner.saved.lock().unwrap().name = value_for_saved;
            }),
        );
    }

    pub fn save_startup(&self) {
        let snap = self.inner.state.get_snapshot();
        let value = snap.startup.trim().to_owned();

        let unchanged = snap.saving == 0 && value == self.inner.saved.lock().unwrap().startup;
        if unchanged {
            return;
        }

        let inner = Arc::clone(&self.inner);
        let value_for_saved = value.clone();
        self.inner.enqueue(
            ProjectPatch {
                name: None,
                icon: None,
                commands: Some(ProjectCommandsMeta {
                    start: Some(value),
                }),
            },
            Box::new(move || {
                inner.saved.lock().unwrap().startup = value_for_saved;
            }),
        );
    }

    fn save_icon(&self, color: Option<String>, icon_override: Option<String>) {
        let snap = self.inner.state.get_snapshot();
        {
            let saved = self.inner.saved.lock().unwrap();
            if snap.saving == 0 && color == saved.color && icon_override == saved.icon_override {
                return;
            }
        }

        let inner = Arc::clone(&self.inner);
        let color_for_saved = color.clone();
        let override_for_saved = icon_override.clone();
        self.inner.enqueue(
            ProjectPatch {
                name: None,
                icon: Some(ProjectIconMeta {
                    color: Some(color.unwrap_or_default()),
                    override_icon: Some(icon_override.unwrap_or_default()),
                }),
                commands: None,
            },
            Box::new(move || {
                let mut saved = inner.saved.lock().unwrap();
                saved.color = color_for_saved;
                saved.icon_override = override_for_saved;
            }),
        );
    }

    pub fn set_color(&self, value: Option<String>) {
        let current_override = self.inner.state.get_snapshot().icon_override;
        self.inner.state.update(|s| {
            s.color = value.clone();
        });
        self.save_icon(value, current_override);
    }

    fn select_file(&self, file: &ProjectImageFile) {
        if !file.mime_type.starts_with("image/") {
            return;
        }
        let result = file.data_url.clone();
        self.inner.state.update(|s| {
            s.icon_override = Some(result.clone());
        });
        self.inner.state.update(|s| {
            s.icon_hover = false;
        });
        let color = self.inner.state.get_snapshot().color;
        self.save_icon(color, Some(result));
    }

    pub fn drop_file(&self, file: Option<&ProjectImageFile>) {
        self.inner.state.update(|s| {
            s.drag_over = false;
        });
        if let Some(file) = file {
            self.select_file(file);
        }
    }

    pub fn drag_over(&self) {
        self.inner.state.update(|s| {
            s.drag_over = true;
        });
    }

    pub fn drag_leave(&self) {
        self.inner.state.update(|s| {
            s.drag_over = false;
        });
    }

    pub fn input_change(&self, file: Option<&ProjectImageFile>) {
        if let Some(file) = file {
            self.select_file(file);
        }
    }

    /// Removes the icon override when hovering over an existing override; otherwise triggers the file input.
    /// Returns `true` when the file input trigger was requested.
    pub fn icon_click(&self) -> bool {
        let snap = self.inner.state.get_snapshot();
        let has_override = snap
            .icon_override
            .as_deref()
            .is_some_and(|value| !value.is_empty());
        if has_override && snap.icon_hover {
            self.inner.state.update(|s| {
                s.icon_override = Some(String::new());
            });
            self.save_icon(snap.color, Some(String::new()));
            return false;
        }

        if let Some(trigger) = self.inner.icon_trigger.lock().unwrap().as_ref().cloned() {
            trigger();
        }
        true
    }

    pub fn set_icon_input(&self, trigger: Option<IconInputTriggerFn>) {
        *self.inner.icon_trigger.lock().unwrap() = trigger;
    }

    /// Awaits completion of all queued persistence operations in FIFO order.
    pub async fn flush(&self) {
        Arc::clone(&self.inner).drain_queue().await;
    }
}

pub fn create_edit_project_model(props: EditProjectProps) -> EditProjectModel {
    let folder = get_filename(Some(&props.project.worktree));
    let initial_name = project_name(&props.project).unwrap_or(folder);
    let icon = project_icon(&props.project);
    let color = icon.as_ref().and_then(|i| i.color.clone());
    let icon_override = icon.and_then(|i| i.override_icon);
    let startup = project_commands(&props.project)
        .and_then(|c| c.start)
        .unwrap_or_default();

    let state = settings_state(EditProjectState {
        name: initial_name,
        color: color.clone(),
        icon_override: icon_override.clone(),
        startup: startup.clone(),
        drag_over: false,
        icon_hover: false,
        saving: 0,
    });

    let saved = SavedValues {
        name: project_name(&props.project).unwrap_or_default(),
        startup: startup.trim().to_owned(),
        color,
        icon_override,
    };

    EditProjectModel {
        inner: Arc::new(EditProjectInner {
            project: props.project,
            state,
            saved: Mutex::new(saved),
            persist: props.persist,
            notify: props.notify,
            icon_trigger: Mutex::new(None),
            pending: Mutex::new(VecDeque::new()),
            draining: AtomicBool::new(false),
            drain_lock: tokio::sync::Mutex::new(()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::types::Project;
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::Notify;

    fn sample_project(name: Option<&str>) -> LocalProject {
        let mut extra = BTreeMap::new();
        extra.insert("icon".to_owned(), json!({ "color": "mint" }));
        extra.insert(
            "commands".to_owned(),
            json!({ "start": "  npm run dev  " }),
        );
        LocalProject {
            project: Some(Project {
                id: "proj_1".to_owned(),
                worktree: "/workspace/my-repo".to_owned(),
                name: name.map(str::to_owned),
                extra,
                ..Default::default()
            }),
            worktree: "/workspace/my-repo".to_owned(),
            expanded: true,
        }
    }

    #[tokio::test]
    async fn saves_name_startup_color_and_queues_reverts_while_saving() {
        let gate = Arc::new(Notify::new());
        let patches = Arc::new(Mutex::new(Vec::<ProjectPatch>::new()));
        let first_started = Arc::new(Notify::new());
        let call_count = Arc::new(AtomicUsize::new(0));

        let gate_cb = Arc::clone(&gate);
        let patches_cb = Arc::clone(&patches);
        let started_cb = Arc::clone(&first_started);
        let count_cb = Arc::clone(&call_count);

        let model = create_edit_project_model(EditProjectProps {
            project: sample_project(None),
            persist: Arc::new(move |patch| {
                let gate = Arc::clone(&gate_cb);
                let patches = Arc::clone(&patches_cb);
                let started = Arc::clone(&started_cb);
                let count = Arc::clone(&count_cb);
                Box::pin(async move {
                    let n = count.fetch_add(1, Ordering::SeqCst);
                    patches.lock().unwrap().push(patch);
                    if n == 0 {
                        started.notify_one();
                        gate.notified().await;
                    }
                    Ok(())
                })
            }),
            notify: Arc::new(|_| {}),
        });

        assert_eq!(model.folder_name(), "my-repo");
        assert_eq!(model.default_name(), "my-repo");
        assert_eq!(model.source().get_snapshot().name, "my-repo");

        // No-op saves when unchanged and not saving.
        model.save_name();
        model.save_startup();
        assert_eq!(model.source().get_snapshot().saving, 0);

        // First name edit starts saving.
        model.update(|s| s.name = "Custom Name".to_owned());
        model.save_name();
        first_started.notified().await;
        assert_eq!(model.source().get_snapshot().saving, 1);

        // Reverting to folder name while first write is in flight MUST still queue `name: ""`.
        model.update(|s| s.name = "my-repo".to_owned());
        model.save_name();
        assert_eq!(model.source().get_snapshot().saving, 2);

        gate.notify_one();
        model.flush().await;
        assert_eq!(model.source().get_snapshot().saving, 0);

        let recorded = patches.lock().unwrap().clone();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0].name.as_deref(), Some("Custom Name"));
        assert_eq!(recorded[1].name.as_deref(), Some(""));

        // Startup command trims whitespace.
        model.update(|s| s.startup = "  cargo run  ".to_owned());
        model.save_startup();
        model.flush().await;
        assert_eq!(
            patches
                .lock()
                .unwrap()
                .last()
                .and_then(|p| p.commands.as_ref())
                .and_then(|c| c.start.as_deref()),
            Some("cargo run")
        );

        // Color update persists icon patch.
        model.set_color(Some("blue".to_owned()));
        model.flush().await;
        assert_eq!(
            patches.lock().unwrap().last().and_then(|p| p.icon.clone()),
            Some(ProjectIconMeta {
                color: Some("blue".to_owned()),
                override_icon: Some(String::new()),
            })
        );
    }

    #[tokio::test]
    async fn handles_drag_drop_image_filtering_icon_click_and_error_notification() {
        let errors = Arc::new(Mutex::new(Vec::<ProjectActionError>::new()));
        let errors_cb = Arc::clone(&errors);
        let patches = Arc::new(Mutex::new(Vec::<ProjectPatch>::new()));
        let patches_cb = Arc::clone(&patches);
        let fail_next = Arc::new(AtomicBool::new(true));
        let fail_cb = Arc::clone(&fail_next);

        let model = create_edit_project_model(EditProjectProps {
            project: sample_project(Some("App")),
            persist: Arc::new(move |patch| {
                let patches = Arc::clone(&patches_cb);
                let fail = Arc::clone(&fail_cb);
                Box::pin(async move {
                    patches.lock().unwrap().push(patch);
                    if fail.swap(false, Ordering::SeqCst) {
                        Err(ProjectActionError::Error("save failed".to_owned()))
                    } else {
                        Ok(())
                    }
                })
            }),
            notify: Arc::new(move |err| {
                errors_cb.lock().unwrap().push(err);
            }),
        });

        // Failed write notifies and does not update saved state or leave saving stuck.
        model.update(|s| s.name = "Broken".to_owned());
        model.save_name();
        model.flush().await;
        assert_eq!(model.source().get_snapshot().saving, 0);
        assert_eq!(
            *errors.lock().unwrap(),
            vec![ProjectActionError::Error("save failed".to_owned())]
        );

        // Retrying the same name succeeds because failed write did not advance `saved.name`.
        model.save_name();
        model.flush().await;
        assert_eq!(patches.lock().unwrap().len(), 2);

        // Non-image file drop is ignored while clearing drag_over.
        model.drag_over();
        assert!(model.source().get_snapshot().drag_over);
        model.drop_file(Some(&ProjectImageFile {
            mime_type: "text/plain".to_owned(),
            data_url: "data:text/plain;base64,abc".to_owned(),
        }));
        assert!(!model.source().get_snapshot().drag_over);
        assert_eq!(model.source().get_snapshot().icon_override, None);

        // Image file input sets icon_override, clears hover, and persists.
        let trigger_hits = Arc::new(AtomicUsize::new(0));
        let trigger_cb = Arc::clone(&trigger_hits);
        model.set_icon_input(Some(Arc::new(move || {
            trigger_cb.fetch_add(1, Ordering::SeqCst);
        })));

        assert!(model.icon_click());
        assert_eq!(trigger_hits.load(Ordering::SeqCst), 1);

        model.update(|s| s.icon_hover = true);
        model.input_change(Some(&ProjectImageFile {
            mime_type: "image/png".to_owned(),
            data_url: "data:image/png;base64,iVBOR".to_owned(),
        }));
        model.flush().await;
        assert_eq!(
            model.source().get_snapshot().icon_override.as_deref(),
            Some("data:image/png;base64,iVBOR")
        );
        assert!(!model.source().get_snapshot().icon_hover);

        // Clicking icon while hovered with an existing override clears the override instead of opening picker.
        model.update(|s| s.icon_hover = true);
        assert!(!model.icon_click());
        model.flush().await;
        assert_eq!(trigger_hits.load(Ordering::SeqCst), 1);
        assert_eq!(
            model.source().get_snapshot().icon_override.as_deref(),
            Some("")
        );

        model.drag_over();
        model.drag_leave();
        assert!(!model.source().get_snapshot().drag_over);
    }
}
