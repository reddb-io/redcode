//! Native controls for recipe revisions, archived checkouts and execution memory.
use super::*;
use redcode_client::{
    RedcodeClient,
    agents_workspace::{self as wire, Capture, Recipe},
};
use reddb_design_system_gpui::gpui::component::input::InputState;
use serde_json::json;

#[derive(Default)]
pub(crate) struct State {
    directory: String,
    project: String,
    root: String,
    archives: Vec<Value>,
    worker: Option<String>,
    editor: Option<(Recipe, Vec<Entity<InputState>>)>,
    pending: Option<(AgentsView, String, Action)>,
    ticket: u64,
    busy: bool,
    notice: Option<(AgentsView, String)>,
}

#[derive(Clone)]
enum Action {
    Save(String, Value),
    Run(String, Value),
    Restore(String, String, Value),
    Archive(String, String, String),
    Capture(Capture, String),
}

impl Action {
    async fn execute(self, client: RedcodeClient) -> Result<String, String> {
        let result = match self {
            Self::Save(directory, body) => client
                .save_project_environments_recipes(&directory, body)
                .await
                .map_err(|_| "Recipe not saved. Check the revision, Vault bindings and active environments.")?,
            Self::Run(directory, body) => client
                .run_project_environment(&directory, body)
                .await
                .map_err(|_| "Recipe operation failed. Refresh and verify the revision.")?,
            Self::Restore(project, root, archive) => client
                .restore_worktree(&project, &root, &archive)
                .await
                .map_err(|_| "Could not restore this archive. Refresh the project and check setup.")?,
            Self::Archive(project, path, head) => client
                .archive_worktree(&project, &path, &head)
                .await
                .map_err(|_| "Could not archive this revision. Inspect the checkout again.")?,
            Self::Capture(op, kind) => return client.capture_action(op, &kind).await,
        };
        let data = result.get("data").unwrap_or(&result);
        Ok(if let Some(reference) = data["reference"].as_str() {
            format!("Archived as {reference}")
        } else if let Some(state) = data["state"].as_str() {
            format!("Environment state · {state}")
        } else if let Some(revision) = data["revision"].as_u64() {
            format!("Recipe saved · Revision {revision}")
        } else if let Some(path) = data["directory"].as_str() {
            format!("Restored to {path}")
        } else {
            "Request accepted.".into()
        })
    }
}

fn rows<'a>(data: &'a Value, key: &str) -> &'a [Value] {
    data[key].as_array().map_or(&[], Vec::as_slice)
}
fn line(a: &Appearance, text: impl Into<String>) -> Text {
    Text::new(a, text.into())
        .role(TextRole::Caption)
        .muted(true)
}

impl RedcodeDesktop {
    pub(crate) fn load_workspace(
        &mut self,
        view: AgentsView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.active_directory(cx);
        let generation = self.generation;
        let client = self.client.clone();
        let ui = &mut self.workspace_ui;
        if ui.busy {
            return;
        }
        ui.ticket = ui.ticket.wrapping_add(1);
        let ticket = ui.ticket;
        if !matches!(view, AgentsView::Memory) && ui.directory != dir {
            ui.directory = dir.clone();
            ui.editor = None;
            ui.pending = None;
            ui.project.clear();
            ui.root.clear();
            ui.archives.clear();
            self.project_envs = None;
            self.worktree_inspect_result = None;
            self.worktrees.clear();
        }
        if ui.pending.as_ref().is_some_and(|(v, _, _)| *v != view) {
            ui.pending = None;
        }
        let target = ui.worker.clone();
        let job = self.runtime.spawn(async move {
            match view {
                AgentsView::ProjectEnvironments => {
                    let data = if dir.is_empty() {
                        None
                    } else {
                        client.list_project_environments_for(&dir).await.ok()
                    };
                    Loaded::Recipes(
                        data.map(|mut x| x.get_mut("data").map(Value::take).unwrap_or(x)),
                    )
                }
                AgentsView::Worktrees => {
                    let Some((project, root)) = client.worktree_project(&dir).await else {
                        return Loaded::Missing;
                    };
                    let Ok(list) = client.list_worktrees_by_project(&project).await else {
                        return Loaded::Missing;
                    };
                    let archived = client.worktree_archives(&project).await.ok();
                    Loaded::Trees(project, root, list, archived)
                }
                _ => {
                    let (snapshot, captures) = client.execution_memory(target.as_deref()).await;
                    Loaded::Memory(snapshot, captures)
                }
            }
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = job.await;
            let _ = owner.update_in(cx, |app, window, cx| {
                if generation != app.generation || ticket != app.workspace_ui.ticket {
                    return;
                }
                let ui = &mut app.workspace_ui;
                match result.unwrap_or(Loaded::Missing) {
                    Loaded::Recipes(v) => app.project_envs = v,
                    Loaded::Trees(project, root, list, archived) => {
                        ui.project = project;
                        ui.root = root;
                        app.worktrees = list;
                        if archived.is_none() {
                            ui.notice =
                                Some((view, "Archives unavailable. Refresh to retry.".into()));
                        }
                        ui.archives = archived.unwrap_or_default();
                    }
                    Loaded::Memory(snapshot, captures) => {
                        app.memory_snapshot = snapshot;
                        app.memory_captures = captures;
                        if app.memory_captures.as_ref().is_some_and(|v| {
                            v.iter()
                                .any(|r| matches!(r["state"].as_str(), Some("pending" | "running")))
                        }) {
                            cx.spawn_in(window, async move |owner, cx| {
                                cx.background_executor()
                                    .timer(std::time::Duration::from_secs(3))
                                    .await;
                                let _ = owner.update_in(cx, |app, w, cx| {
                                    if app.generation == generation
                                        && app.workspace_ui.ticket == ticket
                                        && app.page == crate::state::Page::Harnesses
                                        && app.agents_view == view
                                        && app.workspace_ui.pending.is_none()
                                    {
                                        app.load_workspace(view, w, cx);
                                    }
                                });
                            })
                            .detach();
                        }
                    }
                    Loaded::Missing => {
                        ui.project.clear();
                        ui.archives.clear();
                        app.worktrees.clear();
                        ui.notice = Some((
                            view,
                            "Select a session in a Git project and refresh.".into(),
                        ));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn execute_workspace(
        &mut self,
        view: AgentsView,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_ui.busy || self.agents_view != view {
            return;
        }
        if view != AgentsView::Memory && self.workspace_ui.directory != self.active_directory(cx) {
            self.load_workspace(view, w, cx);
            return;
        }
        let ui = &mut self.workspace_ui;
        ui.ticket = ui.ticket.wrapping_add(1);
        ui.busy = true;
        ui.pending = None;
        ui.notice = Some((view, "Submitting…".into()));
        let generation = self.generation;
        let task = self.runtime.spawn(action.execute(self.client.clone()));
        cx.spawn_in(w, async move |owner, cx| {
            let result = task
                .await
                .unwrap_or_else(|_| Err("Operation interrupted. Refresh before retrying.".into()));
            let _ = owner.update_in(cx, |app, w, cx| {
                if generation != app.generation {
                    return;
                }
                app.workspace_ui.busy = false;
                if result.is_ok() {
                    if view == AgentsView::ProjectEnvironments {
                        app.workspace_ui.editor = None;
                    }
                    if view == AgentsView::Worktrees {
                        app.worktree_inspect_result = None;
                    }
                }
                app.workspace_ui.notice = Some((view, result.unwrap_or_else(|s| s)));
                if matches!(
                    app.agents_view,
                    AgentsView::Worktrees | AgentsView::Memory | AgentsView::ProjectEnvironments
                ) {
                    app.load_workspace(app.agents_view, w, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn review_button(
        &self,
        a: &Appearance,
        key: String,
        label: &'static str,
        target: String,
        action: Action,
        cx: &mut Context<Self>,
    ) -> Button {
        let view = self.agents_view;
        Button::new(a, SharedString::from(key), label)
            .size(ControlSize::Sm)
            .variant(ButtonVariant::Secondary)
            .on_click(cx.listener(move |app, _, _, cx| {
                if app.workspace_ui.busy {
                    return;
                }
                app.workspace_ui.pending =
                    Some((view, format!("{label} · {target}"), action.clone()));
                app.workspace_ui.notice = None;
                cx.notify();
            }))
    }

    pub(super) fn workspace_review(&self, a: &Appearance, cx: &mut Context<Self>) -> Div {
        let mut block = div().flex().flex_col().gap(a.spatial().gap_sm());
        if let Some((view, text)) = &self.workspace_ui.notice
            && *view == self.agents_view
        {
            block = block.child(Text::new(a, text.clone()).role(TextRole::Body));
        }
        if let Some((view, target, action)) = &self.workspace_ui.pending
            && *view == self.agents_view
        {
            let op = action.clone();
            let scope = *view;
            block = block.child(
                Card::new(a)
                    .padding(CardPadding::Sm)
                    .child(Text::new(a, target.clone()).medium(true))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(a.spatial().gap_sm())
                            .child(
                                Button::new(a, "workspace-confirm", "Confirm")
                                    .variant(ButtonVariant::Primary)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(move |app, _, w, cx| {
                                        app.execute_workspace(scope, op.clone(), w, cx)
                                    })),
                            )
                            .child(
                                Button::new(a, "workspace-cancel", "Cancel")
                                    .variant(ButtonVariant::Ghost)
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(|app, _, w, cx| {
                                        app.workspace_ui.pending = None;
                                        app.load_workspace(app.agents_view, w, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }
        block
    }
    fn edit_recipe(&mut self, draft: Recipe, w: &mut Window, cx: &mut Context<Self>) {
        if self.workspace_ui.busy {
            return;
        }
        let fields = draft
            .fields
            .iter()
            .map(|s| cx.new(|cx| InputState::new(w, cx).default_value(s.clone())))
            .collect();
        self.workspace_ui.pending = None;
        self.workspace_ui.notice = None;
        self.workspace_ui.editor = Some((draft, fields));
        cx.notify();
    }

    pub(super) fn render_agents_project_envs(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = a.spatial();
        let ui = &self.workspace_ui;
        let view = AgentsView::ProjectEnvironments;
        let mut root = div()
            .flex()
            .flex_col()
            .max_w(px(960.))
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Project Environments")
                    .eyebrow("WORKSPACES")
                    .description("Manage checkout recipes and project Vault bindings.")
                    .action(icon_button(
                        a,
                        "refresh-recipes",
                        RcIcon::Refresh,
                        "Refresh recipes",
                        false,
                        false,
                        cx.listener(move |app, _, w, cx| app.load_workspace(view, w, cx)),
                    )),
            )
            .child(self.workspace_review(a, cx));
        if ui.directory != self.active_directory(cx) {
            return root
                .child(line(a, "Refresh to load the selected project."))
                .into_any_element();
        }
        if let Some((draft, fields)) = &ui.editor {
            let title = if draft.revision == 0 {
                "New recipe".into()
            } else {
                format!("Edit {} · Revision {}", draft.fields[0], draft.revision)
            };
            let mut buttons = div().flex().flex_wrap().gap(s.gap_sm());
            for (id, name, compose) in [
                ("backend-cmd", "Commands", false),
                ("backend-compose", "Compose", true),
            ] {
                buttons = buttons.child(
                    Button::new(a, id, name)
                        .variant(if compose == draft.compose {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Secondary
                        })
                        .size(ControlSize::Sm)
                        .on_click(cx.listener(move |app, _, _, cx| {
                            if let Some((draft, _)) = &mut app.workspace_ui.editor {
                                draft.compose = compose;
                            }
                            cx.notify();
                        })),
                );
            }
            let mut form = div()
                .flex()
                .flex_col()
                .gap(s.gap_sm())
                .child(Text::new(a, title).medium(true))
                .child(line(a, draft.directory.clone()))
                .child(buttons);
            for (i, field) in fields.iter().enumerate() {
                if !draft.visible(i) {
                    continue;
                }
                let label = wire::FIELDS[i];
                form = form.child(line(a, label)).child(a.field(
                    SharedString::from(format!("recipe-field-{i}")),
                    field,
                    label,
                ));
            }
            form = form
                .child(line(
                    a,
                    "Use Vault names only. Saving does not run commands.",
                ))
                .child(
                    div()
                        .flex()
                        .gap(s.gap_sm())
                        .child(
                            Button::new(a, "save-recipe", "Save recipe")
                                .size(ControlSize::Sm)
                                .variant(ButtonVariant::Primary)
                                .on_click(cx.listener(move |app, _, w, cx| {
                                    let Some((r, inputs)) = &app.workspace_ui.editor else {
                                        return;
                                    };
                                    let text = inputs
                                        .iter()
                                        .map(|v| v.read(cx).value().to_string())
                                        .collect::<Vec<_>>();
                                    match r
                                        .save(&text.iter().map(String::as_str).collect::<Vec<_>>())
                                    {
                                        Ok(body) => app.execute_workspace(
                                            view,
                                            Action::Save(r.directory.clone(), body),
                                            w,
                                            cx,
                                        ),
                                        Err(e) => {
                                            app.workspace_ui.notice = Some((view, e.into()));
                                            cx.notify();
                                        }
                                    }
                                })),
                        )
                        .child(
                            Button::new(a, "cancel-recipe", "Cancel")
                                .size(ControlSize::Sm)
                                .variant(ButtonVariant::Ghost)
                                .on_click(cx.listener(|app, _, _, cx| {
                                    if !app.workspace_ui.busy {
                                        app.workspace_ui.editor = None;
                                        app.workspace_ui.notice = None;
                                        cx.notify();
                                    }
                                })),
                        ),
                );
            return root.child(Card::new(a).child(form)).into_any_element();
        }
        let Some(data) = self
            .project_envs
            .as_ref()
            .filter(|d| d["recipes"].is_array())
        else {
            return root
                .child(
                    EmptyState::new(a, "env-unavailable", "Project environments unavailable")
                        .description("Select a project session and refresh."),
                )
                .into_any_element();
        };
        root = root.child(line(a, ui.directory.clone())).child(
            Button::new(a, "add-recipe", "New recipe")
                .size(ControlSize::Sm)
                .variant(ButtonVariant::Primary)
                .on_click(cx.listener(|app, _, w, cx| {
                    app.edit_recipe(Recipe::new(&app.workspace_ui.directory), w, cx);
                })),
        );
        let recipes = rows(data, "recipes");
        if recipes.is_empty() {
            root = root.child(line(a, "No environment recipes in this project."));
        }
        for (i, item) in recipes.iter().enumerate() {
            let Some(draft) = Recipe::edit(&ui.directory, item) else {
                root = root.child(line(a, "Incomplete recipe. Refresh before editing."));
                continue;
            };
            let id = &draft.fields[0];
            let revision = draft.revision;
            let state = rows(data, "environments")
                .iter()
                .find(|v| v["recipeID"] == *id)
                .and_then(|v| v["state"].as_str())
                .unwrap_or("Not started");
            let mut bar = div().flex().flex_wrap().gap(s.gap_sm());
            for (label, action) in wire::RECIPE_ACTIONS {
                let request = json!({"recipeID":id,"revision":revision,"action":action,"requestID":format!("gpui-{}-{}-{i}-{action}",std::process::id(),clock_now())});
                bar = bar.child(self.review_button(
                    a,
                    format!("env-{action}-{i}"),
                    label,
                    format!("{id} · Revision {revision} · {}", ui.directory),
                    Action::Run(ui.directory.clone(), request),
                    cx,
                ));
            }
            let header = Text::new(a, draft.fields[1].clone()).medium(true);
            let info = format!(
                "{id} · {} · Revision {revision} · {state}",
                item["backend"].as_str().unwrap_or_default()
            );
            bar = bar.child(
                Button::new(
                    a,
                    SharedString::from(format!("edit-recipe-{i}")),
                    "Edit recipe",
                )
                .size(ControlSize::Sm)
                .variant(ButtonVariant::Ghost)
                .on_click(cx.listener(move |app, _, w, cx| app.edit_recipe(draft.clone(), w, cx))),
            );
            root = root.child(
                Card::new(a)
                    .padding(CardPadding::Sm)
                    .child(header)
                    .child(line(a, info))
                    .child(bar),
            );
        }
        root.into_any_element()
    }

    pub(super) fn archive_rows(&self, a: &Appearance, cx: &mut Context<Self>) -> Div {
        let ui = &self.workspace_ui;
        let mut rows = div().flex().flex_col().gap(a.spatial().gap_sm());
        if !ui.archives.is_empty() {
            rows = rows.child(Eyebrow::new(a, "Archived worktrees"));
        }
        for (i, row) in ui.archives.iter().enumerate() {
            let Some(body) = wire::restore(&ui.project, &ui.root, row) else {
                continue;
            };
            let reference = body["branch"].as_str().unwrap_or_default();
            let head = row["head"].as_str().unwrap_or_default();
            let created = row["createdAt"].as_str().unwrap_or_default();
            let details = format!(
                "{reference} · {head} · Create a new checkout from {} and run project setup.",
                ui.root
            );
            rows = rows.child(
                Card::new(a)
                    .padding(CardPadding::Sm)
                    .child(
                        Text::new(a, format!("{} · {created}", truncate_chars(head, 12)))
                            .medium(true),
                    )
                    .child(line(a, reference.to_owned()))
                    .child(self.review_button(
                        a,
                        format!("restore-{i}"),
                        "Restore",
                        details,
                        Action::Restore(ui.project.clone(), ui.root.clone(), row.clone()),
                        cx,
                    )),
            );
        }
        rows
    }

    pub(super) fn inspect_or_archive(
        &self,
        a: &Appearance,
        path: &str,
        i: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ui = &self.workspace_ui;
        if let Some((dir, v)) = &self.worktree_inspect_result
            && dir == path
            && v["directory"] == path
            && v["target"] == ui.root
            && v["managed"] == true
            && v["dirty"] == false
            && ui.directory != path
            && let Some(head) = v["head"].as_str().filter(|s| !s.is_empty())
        {
            return self
                .review_button(
                    a,
                    format!("archive-{i}"),
                    "Archive",
                    format!("{path} · {head}"),
                    Action::Archive(ui.project.clone(), path.to_owned(), head.to_owned()),
                    cx,
                )
                .into_any_element();
        }
        div().into_any_element()
    }

    pub(crate) fn worktree_lifecycle_action(
        &mut self,
        path: String,
        action: &'static str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ui = &self.workspace_ui;
        if ui.project.is_empty() || ui.directory != self.active_directory(cx) || ui.busy {
            return;
        }
        let project = ui.project.clone();
        let target = ui.root.clone();
        let snapshot = self
            .worktree_inspect_result
            .as_ref()
            .filter(|(p, v)| p == &path && v["directory"] == path && v["target"] == target)
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        if action == "integrate"
            && (snapshot["head"].as_str().is_none()
                || snapshot["targetHead"].as_str().is_none()
                || snapshot["dirty"] != false
                || snapshot["targetDirty"] != false)
        {
            self.workspace_ui.notice = Some((
                AgentsView::Worktrees,
                "Inspect a clean checkout and target before integration.".into(),
            ));
            cx.notify();
            return;
        }
        let msg = self
            .worktree_checkpoint_msg
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let generation = self.generation;
        let client = self.client.clone();
        let wt = path.clone();
        let task = self.runtime.spawn(async move {
            match action {
                "inspect" => client.inspect_worktree(&project, &wt, &target).await,
                "checkpoint" => {
                    client
                        .checkpoint_worktree(
                            &project,
                            &wt,
                            if msg.is_empty() { "checkpoint" } else { &msg },
                        )
                        .await
                }
                "integrate" => {
                    client
                        .integrate_worktree(
                            &project,
                            &wt,
                            &target,
                            snapshot["head"].as_str().unwrap(),
                            snapshot["targetHead"].as_str().unwrap(),
                        )
                        .await
                }
                _ => client
                    .refresh_worktrees(&project)
                    .await
                    .map(|_| Value::Null),
            }
        });
        self.workspace_ui.busy = true;
        self.workspace_ui.pending = None;
        self.workspace_ui.notice = None;
        cx.spawn_in(w, async move |owner, cx| {
            let response = task.await;
            let _ = owner.update_in(cx, |app, w, cx| {
                if app.generation != generation {
                    return;
                }
                let ui = &mut app.workspace_ui;
                ui.busy = false;
                app.worktree_inspect_result = None;
                match response {
                    Ok(Ok(mut v)) if action == "inspect" => {
                        let data = v.get_mut("data").map(Value::take).unwrap_or(v);
                        app.worktree_inspect_result = Some((path, data));
                    }
                    Ok(Ok(_)) => app.load_workspace(AgentsView::Worktrees, w, cx),
                    _ => {
                        ui.notice = Some((
                            AgentsView::Worktrees,
                            format!("Could not {action} this checkout. Refresh and inspect again."),
                        ))
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn open_memory(
        &mut self,
        worker: Option<String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace_ui.busy {
            return;
        }
        self.workspace_ui.worker = worker;
        self.workspace_ui.pending = None;
        self.workspace_ui.notice = None;
        self.memory_captures = None;
        self.memory_snapshot = None;
        self.agents_view = AgentsView::Memory;
        self.load_workspace(AgentsView::Memory, w, cx);
        cx.notify();
    }
    pub(super) fn render_agents_memory(
        &self,
        a: &Appearance,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let worker = self.workspace_ui.worker.as_deref();
        let target = worker.unwrap_or("Server");
        let s = a.spatial();
        let mut bar = div().flex().flex_wrap().gap(s.gap_sm());
        if worker.is_some() {
            bar = bar.child(
                Button::new(a, "memory-local", "Server memory")
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Secondary)
                    .on_click(cx.listener(|app, _, w, cx| app.open_memory(None, w, cx))),
            );
        }
        bar = bar.child(
            Button::new(a, "memory-workers", "Workers")
                .size(ControlSize::Sm)
                .variant(ButtonVariant::Secondary)
                .on_click(cx.listener(|app, _, w, cx| {
                    app.agents_view = AgentsView::Servers;
                    app.workspace_ui.pending = None;
                    app.load_agents_view_data(AgentsView::Servers, w, cx);
                    cx.notify();
                })),
        );
        if self.memory_captures.is_some() {
            for op in wire::starts(worker, None) {
                bar = bar.child(self.review_button(
                    a,
                    format!("memory-{}", op.label),
                    op.label,
                    target.into(),
                    Action::Capture(op, String::new()),
                    cx,
                ));
            }
        }
        let mut root = div()
            .max_w(px(960.))
            .flex()
            .flex_col()
            .gap(s.gap_md())
            .child(
                PageHeading::new(a, "Memory Captures")
                    .eyebrow("INFRASTRUCTURE")
                    .description(format!("Target · {target}"))
                    .action(icon_button(
                        a,
                        "memory-refresh",
                        RcIcon::Refresh,
                        "Refresh diagnostics",
                        false,
                        false,
                        cx.listener(|app, _, w, cx| app.load_workspace(AgentsView::Memory, w, cx)),
                    )),
            )
            .child(self.workspace_review(a, cx))
            .child(bar);
        if let Some(captures) = &self.memory_captures {
            if captures.is_empty() {
                root = root.child(line(a, "No captures on this target."));
            }
            for (i, row) in captures.iter().enumerate() {
                let id = row["id"].as_str().unwrap_or_default();
                let kind = row["kind"].as_str().unwrap_or_default();
                let state = row["state"].as_str().unwrap_or_default();
                let process = row["target"]["pid"]
                    .as_u64()
                    .map(|pid| format!("PID {pid}"))
                    .unwrap_or_else(|| target.into());
                let size = row["size"]
                    .as_f64()
                    .map(|b| format!(" · {:.1} MiB", b / 1048576.))
                    .unwrap_or_default();
                let mut actions = div().flex().flex_wrap().gap(s.gap_sm());
                for op in wire::controls(worker, row) {
                    let destination = if op.label == "Download" {
                        " · Save to Downloads"
                    } else {
                        ""
                    };
                    actions = actions.child(self.review_button(
                        a,
                        format!("capture-{i}-{}", op.label),
                        op.label,
                        format!("{target} · {id}{destination}"),
                        Action::Capture(op, kind.into()),
                        cx,
                    ));
                }
                root = root.child(
                    Card::new(a)
                        .padding(CardPadding::Sm)
                        .child(
                            Text::new(a, format!("{kind} · {process} · {state}{size}"))
                                .medium(true),
                        )
                        .child(line(a, id.to_owned()))
                        .child(actions),
                );
            }
        } else {
            root = root.child(line(
                a,
                "Captures unavailable for this target. Refresh to retry.",
            ));
        }
        if let Some(snapshot) = &self.memory_snapshot {
            let entries = rows(snapshot, "entries");
            root = root.child(Eyebrow::new(a, "Execution memory"));
            if entries.is_empty() {
                root = root.child(line(a, "No tracked processes."));
            }
            for (i, process) in entries.iter().enumerate() {
                let title = sanitize_text(process["title"].as_str().unwrap_or_default());
                let size = process["residentBytes"]
                    .as_f64()
                    .map(|b| format!("{:.1} MiB RSS", b / 1048576.))
                    .unwrap_or_else(|| {
                        process["reason"]
                            .as_str()
                            .unwrap_or("Unavailable")
                            .to_string()
                    });
                let pid = process["pid"]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into());
                let mut card = Card::new(a)
                    .padding(CardPadding::Sm)
                    .child(Text::new(a, title).medium(true))
                    .child(line(a, format!("PID {pid} · {size}")));
                if self.memory_captures.is_some() {
                    for op in wire::starts(worker, Some(process)) {
                        card = card.child(self.review_button(
                            a,
                            format!("process-{i}"),
                            op.label,
                            format!("{target} · PID {pid}"),
                            Action::Capture(op, String::new()),
                            cx,
                        ));
                    }
                }
                root = root.child(card);
            }
        } else {
            root = root.child(line(a, "Process memory unavailable for this target."));
        }
        root.into_any_element()
    }
}

enum Loaded {
    Missing,
    Recipes(Option<Value>),
    Trees(
        String,
        String,
        Vec<redcode_client::WorktreeInfo>,
        Option<Vec<Value>>,
    ),
    Memory(Option<Value>, Option<Vec<Value>>),
}

#[cfg(test)]
mod tests {
    use super::{Action, Recipe};
    use crate::state::{AgentsView, Page};
    use reddb_design_system_gpui::gpui::test::TestWindowExt as _;
    use serde_json::json;

    #[test]
    fn native_workspace_renders_revisions_archives_and_scoped_captures() {
        let (mut app, handle, entity) = crate::tests_headless::open_headless_desktop();
        app.update_window(handle,|_,w,cx|{
            entity.update(cx,|d,cx|{
                d.page=Page::Harnesses;
                d.agents_view=AgentsView::ProjectEnvironments;
                let dir=d.active_directory(cx);
                d.workspace_ui.directory=dir.clone();
                let sample=json!({"id":"dev","name":"Build","revision":7,"backend":"commands","composeFile":"app.yaml","prepare":"","start":"up","stop":"down","validate":"check","timeoutSeconds":300,"secrets":{"DB":"db"}});
                d.project_envs=Some(json!({"recipes":[sample],"environments":[]}));
                cx.notify();
            });
            w.render_frame(cx);
            entity.update(cx,|d,cx|{
                let draft=Recipe::edit(&d.workspace_ui.directory,&d.project_envs.as_ref().unwrap()["recipes"][0]).unwrap();
                d.edit_recipe(draft,w,cx);
                let (editor,fields)=d.workspace_ui.editor.as_ref().unwrap();
                assert_eq!(editor.revision,7);
                assert_eq!(fields[8].read(cx).value().as_ref(),"DB=db");
                cx.notify();
            });
            w.render_frame(cx);
            entity.update(cx,|d,cx|{
                d.agents_view=AgentsView::Worktrees;
                let ui=&mut d.workspace_ui;
                ui.project="fixture".into();
                ui.root="/lab".into();
                let archive=json!({"reference":"refs/redcode/archives/1-abc","head":"cafe","createdAt":"2026-12-16"});
                ui.archives=vec![archive.clone()];
                ui.pending=Some((d.agents_view,"Restore · cafe".into(),Action::Restore(ui.project.clone(),ui.root.clone(),archive)));
                cx.notify();
            });
            w.render_frame(cx);
            entity.update(cx,|d,cx|{
                d.agents_view=AgentsView::Memory;
                d.workspace_ui.worker=Some("lightworker".into());
                d.memory_snapshot=Some(json!({"entries":[{"kind":"task","title":"Sample process","pid":43,"residentBytes":65536}]}));
                d.memory_captures=Some(vec![json!({"id":"cap_test","kind":"samples","state":"completed","size":120}),json!({"id":"cap_pending","kind":"cpu","state":"pending"})]);
                cx.notify();
            });
            w.render_frame(cx);
        }).unwrap();
    }
}
