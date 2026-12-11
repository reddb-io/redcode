//! 1:1 port of `packages/app/src/composer/commands.tsx`.
//!
//! Headless composer command registration controller: model picker with session-ownership fencing
//! and caret restoration, recent/favorite model cycling, variant cycling, provider connect flow,
//! config reload state-machine execution with pending/success/error toasts, and agent cycling
//! (Rule 6: no DOM/JSX).

use crate::composer::editor::dom::{
    CaretAnchor, EditorNode, get_cursor_position, set_cursor_position,
};
use crate::composer::reload_machine::{
    ConfigReloadEffect, ConfigReloadEvent, ConfigReloadState, create_config_reload_state,
    transition_config_reload,
};
use crate::providers::models::models::ModelsController;
use crate::providers::models::selection::{LocalController, ModelKey, ModelSelection};
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::server::errors::{ServerErrorValue, format_server_error};
use crate::schema::model_presentation::{ModelRef, cycle_model as presentation_cycle_model};
use crate::shell::commands::command::{CommandController, CommandOption, KeyboardEvent};
use crate::shell::notifications::toast::{
    AppToastOptions, ToastVariant, dismiss_toast, show_toast,
};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use serde_json::Value;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub type StringAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type ConfigReloadFuture = Pin<Box<dyn Future<Output = Result<(), Value>> + Send>>;
pub type ConfigReloadFn = Arc<dyn Fn() -> ConfigReloadFuture + Send + Sync>;
pub type DialogOnCloseFn = Box<dyn FnOnce() + Send>;
pub type DialogOnPickModelFn = Arc<dyn Fn(String) + Send + Sync>;

/// Headless dialog surface consumed by `useComposerCommands` (`DialogSelectModel` & `DialogConnectProvider`).
pub trait ComposerDialogHost: Send + Sync {
    fn show_select_model(
        &self,
        provider: Option<String>,
        on_close: Option<DialogOnCloseFn>,
    );

    fn show_connect_provider(
        &self,
        directory: String,
        on_pick_model: DialogOnPickModelFn,
    );
}

/// Default no-op dialog host used when no UI layer is attached.
#[derive(Default)]
pub struct NoopComposerDialogHost;

impl ComposerDialogHost for NoopComposerDialogHost {
    fn show_select_model(&self, _provider: Option<String>, _on_close: Option<DialogOnCloseFn>) {}

    fn show_connect_provider(&self, _directory: String, _on_pick_model: DialogOnPickModelFn) {}
}

/// Headless composer editor caret capture & restore surface (replaces `document.querySelector('[data-component="composer-editor"]')`).
pub trait ComposerEditorHost: Send + Sync {
    /// Captures the caret offset when the composer editor currently owns focus/selection.
    fn capture_cursor(&self) -> Option<usize>;

    /// Focuses the composer editor and restores the caret offset if one was captured.
    fn restore_focus_and_cursor(&self, cursor: Option<usize>);
}

#[derive(Default)]
struct HeadlessEditorState {
    nodes: Vec<EditorNode>,
    focused: bool,
    anchor: Option<CaretAnchor>,
    focus_calls: usize,
}

/// Pure in-memory [`ComposerEditorHost`] backed by [`get_cursor_position`] and [`set_cursor_position`].
#[derive(Clone, Default)]
pub struct HeadlessComposerEditorHost {
    state: Arc<Mutex<HeadlessEditorState>>,
}

impl HeadlessComposerEditorHost {
    pub fn new(nodes: Vec<EditorNode>, focused: bool, anchor: Option<CaretAnchor>) -> Self {
        Self {
            state: Arc::new(Mutex::new(HeadlessEditorState {
                nodes,
                focused,
                anchor,
                focus_calls: 0,
            })),
        }
    }

    pub fn set_focused(&self, focused: bool) {
        self.state.lock().unwrap().focused = focused;
    }

    pub fn set_anchor(&self, anchor: Option<CaretAnchor>) {
        self.state.lock().unwrap().anchor = anchor;
    }

    pub fn focused(&self) -> bool {
        self.state.lock().unwrap().focused
    }

    pub fn anchor(&self) -> Option<CaretAnchor> {
        self.state.lock().unwrap().anchor
    }

    pub fn focus_calls(&self) -> usize {
        self.state.lock().unwrap().focus_calls
    }
}

impl ComposerEditorHost for HeadlessComposerEditorHost {
    fn capture_cursor(&self) -> Option<usize> {
        let guard = self.state.lock().unwrap();
        if !guard.focused || guard.anchor.is_none() {
            return None;
        }
        Some(get_cursor_position(&guard.nodes, guard.anchor))
    }

    fn restore_focus_and_cursor(&self, cursor: Option<usize>) {
        let mut guard = self.state.lock().unwrap();
        guard.focused = true;
        guard.focus_calls += 1;
        if let Some(pos) = cursor {
            guard.anchor = Some(set_cursor_position(&guard.nodes, pos));
        }
    }
}

/// Toast sink consumed by `useComposerCommands` (defaults to global `show_toast` / `dismiss_toast`).
pub trait ComposerToastSink: Send + Sync {
    fn show(&self, options: AppToastOptions) -> i64;
    fn dismiss(&self, toast_id: i64);
}

#[derive(Default)]
pub struct GlobalComposerToastSink;

impl ComposerToastSink for GlobalComposerToastSink {
    fn show(&self, options: AppToastOptions) -> i64 {
        show_toast(options)
    }

    fn dismiss(&self, toast_id: i64) {
        let _ = dismiss_toast(toast_id);
    }
}

// Thread-safe session-ownership tracker mirroring `createSessionOwnership` in `session/session-ownership.ts`.
struct OwnershipState {
    session_key: StringAccessorFn,
    current: String,
    generation: u64,
}

impl OwnershipState {
    fn transition(&mut self) {
        let next = (self.session_key)();
        if next == self.current {
            return;
        }
        self.current = next;
        self.generation += 1;
    }
}

#[derive(Clone)]
struct SyncSessionOwnership {
    inner: Arc<Mutex<OwnershipState>>,
}

struct CapturedSyncOwnership {
    captured: u64,
    inner: Arc<Mutex<OwnershipState>>,
}

impl CapturedSyncOwnership {
    fn run<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        let mut guard = self.inner.lock().unwrap();
        guard.transition();
        if guard.generation != self.captured {
            return None;
        }
        drop(guard);
        Some(action())
    }
}

impl SyncSessionOwnership {
    fn new(session_key: StringAccessorFn) -> Self {
        let initial = session_key();
        Self {
            inner: Arc::new(Mutex::new(OwnershipState {
                session_key,
                current: initial,
                generation: 0,
            })),
        }
    }

    fn capture(&self) -> CapturedSyncOwnership {
        let mut guard = self.inner.lock().unwrap();
        guard.transition();
        let captured = guard.generation;
        CapturedSyncOwnership {
            captured,
            inner: Arc::clone(&self.inner),
        }
    }

    fn dispose(&self) {
        self.inner.lock().unwrap().generation += 1;
    }
}

struct ReloadRuntime {
    state: ConfigReloadState,
    toast: Option<i64>,
}

struct ComposerCommandsInner {
    language: LanguageContext,
    local: LocalController,
    model: ModelSelection,
    models: ModelsController,
    workspace_directory: StringAccessorFn,
    ownership: SyncSessionOwnership,
    dialog: Arc<dyn ComposerDialogHost>,
    editor: Arc<dyn ComposerEditorHost>,
    toasts: Arc<dyn ComposerToastSink>,
    reload_location: ConfigReloadFn,
    reload: Mutex<ReloadRuntime>,
}

/// Inputs required to register composer commands via [`use_composer_commands`].
pub struct ComposerCommandsInput {
    pub model: Option<ModelSelection>,
    pub language: LanguageContext,
    pub local: LocalController,
    pub models: ModelsController,
    pub workspace_directory: StringAccessorFn,
    pub session_key: StringAccessorFn,
    pub reload_location: ConfigReloadFn,
    pub dialog: Option<Arc<dyn ComposerDialogHost>>,
    pub editor: Option<Arc<dyn ComposerEditorHost>>,
    pub toasts: Option<Arc<dyn ComposerToastSink>>,
}

fn with_category(category: &str, mut option: CommandOption) -> CommandOption {
    option.category = Some(category.to_owned());
    option
}

fn cycle_model_list(
    model: &ModelSelection,
    list: &[ModelRef],
    direction: i8,
) -> Option<ModelRef> {
    let current = model.current().map(|entry| ModelRef {
        provider_id: entry.provider_id().to_owned(),
        model_id: entry.id().to_owned(),
    });
    let listed = model.list();
    let available: Vec<ModelRef> = list
        .iter()
        .filter(|item| {
            listed
                .iter()
                .any(|entry| entry.provider.id == item.provider_id && entry.id() == item.model_id)
        })
        .cloned()
        .collect();
    presentation_cycle_model(&available, current.as_ref(), direction).cloned()
}

fn dispatch_reload(ctx: &Arc<ComposerCommandsInner>, event: ConfigReloadEvent) {
    let next = {
        let mut reload = ctx.reload.lock().unwrap();
        let next = transition_config_reload(reload.state, event);
        reload.state = next.state;
        next
    };

    for effect in next.effects {
        match effect {
            ConfigReloadEffect::ReloadRun { attempt } => {
                let fut = (ctx.reload_location)();
                if let Ok(rt) = tokio::runtime::Handle::try_current() {
                    let ctx_cb = Arc::clone(ctx);
                    rt.spawn(async move {
                        match fut.await {
                            Ok(()) => dispatch_reload(
                                &ctx_cb,
                                ConfigReloadEvent::ReloadSucceeded { attempt },
                            ),
                            Err(cause) => dispatch_reload(
                                &ctx_cb,
                                ConfigReloadEvent::ReloadFailed { attempt, cause },
                            ),
                        }
                    });
                }
            }
            ConfigReloadEffect::ToastPendingShow => {
                let id = ctx.toasts.show(AppToastOptions {
                    variant: Some(ToastVariant::Loading),
                    title: Some(ctx.language.t("command.config.reload.pending", None)),
                    persistent: Some(true),
                    ..AppToastOptions::default()
                });
                ctx.reload.lock().unwrap().toast = Some(id);
            }
            ConfigReloadEffect::ToastPendingDismiss => {
                let id = ctx.reload.lock().unwrap().toast.take();
                if let Some(toast_id) = id {
                    ctx.toasts.dismiss(toast_id);
                }
            }
            ConfigReloadEffect::ToastSucceeded => {
                let _ = ctx.toasts.show(AppToastOptions {
                    variant: Some(ToastVariant::Success),
                    title: Some(ctx.language.t("command.config.reload.done", None)),
                    ..AppToastOptions::default()
                });
            }
            ConfigReloadEffect::ToastFailed { cause } => {
                let language = ctx.language.clone();
                let translator = |key: &str, vars: Option<&BTreeMap<&str, String>>| -> String {
                    let params: Option<UiI18nParams> = vars.map(|map| {
                        map.iter()
                            .map(|(k, v)| ((*k).to_owned(), UiI18nParamValue::String(v.clone())))
                            .collect()
                    });
                    language.t(key, params.as_ref())
                };
                let description = format_server_error(
                    &ServerErrorValue::Json(cause),
                    Some(&translator),
                    None,
                );
                let _ = ctx.toasts.show(AppToastOptions {
                    variant: Some(ToastVariant::Error),
                    title: Some(ctx.language.t("command.config.reload.failed", None)),
                    description: Some(description),
                    ..AppToastOptions::default()
                });
            }
        }
    }
}

fn run_connect_provider(ctx: &Arc<ComposerCommandsInner>) {
    let directory = (ctx.workspace_directory)();
    let dialog = Arc::clone(&ctx.dialog);
    let on_pick_model: DialogOnPickModelFn = Arc::new(move |provider| {
        dialog.show_select_model(Some(provider), None);
    });
    ctx.dialog.show_connect_provider(directory, on_pick_model);
}

fn run_cycle_recent(ctx: &Arc<ComposerCommandsInner>, direction: i8) {
    let recent = ctx.models.recent().list();
    if let Some(next) = cycle_model_list(&ctx.model, &recent, direction) {
        ctx.model.set(Some(ModelKey::from_ref(next)), false);
    }
}

fn run_cycle_favorite(ctx: &Arc<ComposerCommandsInner>, direction: i8) {
    let favorite = ctx.models.favorite().list();
    let Some(next) = cycle_model_list(&ctx.model, &favorite, direction) else {
        let _ = ctx.toasts.show(AppToastOptions {
            title: Some(ctx.language.t("dialog.model.favorite.empty", None)),
            ..AppToastOptions::default()
        });
        return;
    };
    ctx.model.set(Some(ModelKey::from_ref(next)), true);
}

fn run_choose_model(ctx: &Arc<ComposerCommandsInner>) {
    let owner = ctx.ownership.capture();
    let cursor = ctx.editor.capture_cursor();
    let editor = Arc::clone(&ctx.editor);
    let restore_composer: DialogOnCloseFn = Box::new(move || {
        editor.restore_focus_and_cursor(cursor);
    });

    owner.run(|| {
        ctx.dialog.show_select_model(None, Some(restore_composer));
    });
}

fn build_composer_options(ctx: &Arc<ComposerCommandsInner>) -> Vec<CommandOption> {
    let model_category = ctx.language.t("command.category.model", None);
    let agent_category = ctx.language.t("command.category.agent", None);
    let provider_category = ctx.language.t("command.category.provider", None);
    let server_category = ctx.language.t("command.category.server", None);
    let agent_disabled = !ctx.local.agent().visible();

    let ctx_choose = Arc::clone(ctx);
    let ctx_recent_next = Arc::clone(ctx);
    let ctx_recent_prev = Arc::clone(ctx);
    let ctx_fav_next = Arc::clone(ctx);
    let ctx_fav_prev = Arc::clone(ctx);
    let ctx_variant = Arc::clone(ctx);
    let ctx_connect = Arc::clone(ctx);
    let ctx_reload = Arc::clone(ctx);
    let ctx_agent_next = Arc::clone(ctx);
    let ctx_agent_prev = Arc::clone(ctx);

    vec![
        with_category(
            &model_category,
            CommandOption {
                id: "model.choose".to_owned(),
                title: ctx.language.t("command.model.choose", None),
                description: Some(ctx.language.t("command.model.choose.description", None)),
                keybind: Some("mod+'".to_owned()),
                slash: Some("model".to_owned()),
                on_select: Some(Arc::new(move |_, _| run_choose_model(&ctx_choose))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &model_category,
            CommandOption {
                id: "model.recent.next".to_owned(),
                title: ctx.language.t("command.model.recent.next", None),
                description: Some(ctx.language.t("command.model.recent.next.description", None)),
                keybind: Some("f2".to_owned()),
                editable: Some(true),
                on_select: Some(Arc::new(move |_, _| run_cycle_recent(&ctx_recent_next, 1))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &model_category,
            CommandOption {
                id: "model.recent.previous".to_owned(),
                title: ctx.language.t("command.model.recent.previous", None),
                description: Some(
                    ctx.language
                        .t("command.model.recent.previous.description", None),
                ),
                keybind: Some("shift+f2".to_owned()),
                editable: Some(true),
                on_select: Some(Arc::new(move |_, _| run_cycle_recent(&ctx_recent_prev, -1))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &model_category,
            CommandOption {
                id: "model.favorite.next".to_owned(),
                title: ctx.language.t("command.model.favorite.next", None),
                description: Some(
                    ctx.language
                        .t("command.model.favorite.next.description", None),
                ),
                on_select: Some(Arc::new(move |_, _| run_cycle_favorite(&ctx_fav_next, 1))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &model_category,
            CommandOption {
                id: "model.favorite.previous".to_owned(),
                title: ctx.language.t("command.model.favorite.previous", None),
                description: Some(
                    ctx.language
                        .t("command.model.favorite.previous.description", None),
                ),
                on_select: Some(Arc::new(move |_, _| run_cycle_favorite(&ctx_fav_prev, -1))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &model_category,
            CommandOption {
                id: "model.variant.cycle".to_owned(),
                title: ctx.language.t("command.model.variant.cycle", None),
                description: Some(
                    ctx.language
                        .t("command.model.variant.cycle.description", None),
                ),
                keybind: Some("shift+mod+d".to_owned()),
                on_select: Some(Arc::new(move |_, _| ctx_variant.model.variant().cycle())),
                ..CommandOption::default()
            },
        ),
        with_category(
            &provider_category,
            CommandOption {
                id: "provider.connect".to_owned(),
                title: ctx.language.t("command.provider.connect", None),
                description: Some(
                    ctx.language
                        .t("command.provider.connect.redcodeDescription", None),
                ),
                slash: Some("connect".to_owned()),
                on_select: Some(Arc::new(move |_, _| run_connect_provider(&ctx_connect))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &server_category,
            CommandOption {
                id: "config.reload".to_owned(),
                title: ctx.language.t("command.config.reload", None),
                description: Some(ctx.language.t("command.config.reload.description", None)),
                slash: Some("reload".to_owned()),
                on_select: Some(Arc::new(move |_, _| {
                    dispatch_reload(&ctx_reload, ConfigReloadEvent::ReloadRequested);
                })),
                ..CommandOption::default()
            },
        ),
        with_category(
            &agent_category,
            CommandOption {
                id: "agent.cycle".to_owned(),
                title: ctx.language.t("command.agent.cycle", None),
                description: Some(ctx.language.t("command.agent.cycle.description", None)),
                // Shift+Tab is the TUI's binding. Tab bindings belong to the composer editor, which runs them only while it
                // has focus and no suggestion list is open; everywhere else Tab keeps moving focus.
                keybind: Some("mod+.,shift+tab".to_owned()),
                when: Some(Arc::new(|event: &KeyboardEvent| event.key != "Tab")),
                slash: Some("agent".to_owned()),
                disabled: Some(agent_disabled),
                on_select: Some(Arc::new(move |_, _| ctx_agent_next.local.agent().move_by(1))),
                ..CommandOption::default()
            },
        ),
        with_category(
            &agent_category,
            CommandOption {
                id: "agent.cycle.reverse".to_owned(),
                title: ctx.language.t("command.agent.cycle.reverse", None),
                description: Some(
                    ctx.language
                        .t("command.agent.cycle.reverse.description", None),
                ),
                keybind: Some("shift+mod+.".to_owned()),
                disabled: Some(agent_disabled),
                on_select: Some(Arc::new(move |_, _| {
                    ctx_agent_prev.local.agent().move_by(-1);
                })),
                ..CommandOption::default()
            },
        ),
    ]
}

/// Handle returned by [`use_composer_commands`] for lifecycle cleanup and direct inspection.
#[derive(Clone)]
pub struct ComposerCommandsHandle {
    registration_id: u64,
    inner: Arc<ComposerCommandsInner>,
}

impl ComposerCommandsHandle {
    pub fn registration_id(&self) -> u64 {
        self.registration_id
    }

    pub fn reload_state(&self) -> ConfigReloadState {
        self.inner.reload.lock().unwrap().state
    }

    pub fn reload_config(&self, event: ConfigReloadEvent) {
        dispatch_reload(&self.inner, event);
    }

    pub fn connect_provider(&self) {
        run_connect_provider(&self.inner);
    }

    pub fn choose_model(&self) {
        run_choose_model(&self.inner);
    }

    pub fn cycle_recent(&self, direction: i8) {
        run_cycle_recent(&self.inner, direction);
    }

    pub fn cycle_favorite(&self, direction: i8) {
        run_cycle_favorite(&self.inner, direction);
    }

    pub fn dispose(&self, command: &mut CommandController) {
        command.unregister(self.registration_id);
        self.inner.ownership.dispose();
    }
}

/// Registers the `"composer"` command set on `command`, mirroring `useComposerCommands`.
pub fn use_composer_commands(
    command: &mut CommandController,
    input: ComposerCommandsInput,
) -> ComposerCommandsHandle {
    let model = input.model.unwrap_or_else(|| input.local.model());
    let inner = Arc::new(ComposerCommandsInner {
        language: input.language,
        local: input.local,
        model,
        models: input.models,
        workspace_directory: input.workspace_directory,
        ownership: SyncSessionOwnership::new(input.session_key),
        dialog: input
            .dialog
            .unwrap_or_else(|| Arc::new(NoopComposerDialogHost)),
        editor: input
            .editor
            .unwrap_or_else(|| Arc::new(HeadlessComposerEditorHost::default())),
        toasts: input
            .toasts
            .unwrap_or_else(|| Arc::new(GlobalComposerToastSink)),
        reload_location: input.reload_location,
        reload: Mutex::new(ReloadRuntime {
            state: create_config_reload_state(),
            toast: None,
        }),
    });

    let options_ctx = Arc::clone(&inner);
    let registration_id = command.register(
        Some("composer".to_owned()),
        Arc::new(move || build_composer_options(&options_ctx)),
    );

    ComposerCommandsHandle {
        registration_id,
        inner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::models::configured::{
        BoxFuture, ConfigModelEntry, ConfiguredModelDataSource, UseConfiguredModelInput,
        use_configured_model,
    };
    use crate::providers::models::models::{
        ModelsDirectory, ModelsProvider, ModelsProviderProps,
    };
    use crate::providers::models::selection::{
        DurableSession, LocalDataSource, LocalProvider, LocalProviderProps,
    };
    use crate::runtime::server::client::ServerConnectionStatus;
    use crate::runtime::server::intelligence::{
        IntelligenceSettingsInput, use_intelligence_settings,
    };
    use crate::runtime::server::runtime::create_global_models;
    use crate::runtime::server::scope::ServerScope;
    use crate::runtime::server::types::{Agent, AgentMode, Model, Provider};
    use crate::settings::model::{SettingsModel, SettingsProviderProps};
    use crate::shell::notifications::toast::Toaster;
    use serde_json::json;
    use std::collections::HashSet;
    use tokio::sync::oneshot;

    type ReloadResultTx = oneshot::Sender<Result<(), Value>>;

    struct StubConfigData;

    impl ConfiguredModelDataSource for StubConfigData {
        fn sync_config(&self, _directory: &str) -> BoxFuture<Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn list_config(&self, _directory: &str) -> Option<Vec<ConfigModelEntry>> {
            Some(Vec::new())
        }
    }

    struct StubLocalData {
        agents: Mutex<Vec<Agent>>,
        providers: Mutex<BTreeMap<String, Provider>>,
        connected: Mutex<Vec<String>>,
    }

    impl LocalDataSource for StubLocalData {
        fn agent_list(&self, _directory: &str) -> Option<crate::runtime::server::global_sync::utils::AgentListInput> {
            Some(
                crate::runtime::server::global_sync::utils::AgentListInput::Normalized(
                    self.agents.lock().unwrap().clone(),
                ),
            )
        }

        fn session_get(&self, _session_id: &str) -> Option<DurableSession> {
            None
        }

        fn providers_all(&self, _directory: &str) -> BTreeMap<String, Provider> {
            self.providers.lock().unwrap().clone()
        }

        fn providers_connected(&self, _directory: &str) -> Vec<Provider> {
            let connected: HashSet<String> =
                self.connected.lock().unwrap().iter().cloned().collect();
            self.providers
                .lock()
                .unwrap()
                .values()
                .filter(|p| connected.contains(&p.id))
                .cloned()
                .collect()
        }
    }

    #[derive(Default)]
    struct RecordingDialogHost {
        select_model_calls: Mutex<Vec<Option<String>>>,
        connect_calls: Mutex<Vec<String>>,
        last_on_close: Mutex<Option<DialogOnCloseFn>>,
        last_on_pick_model: Mutex<Option<DialogOnPickModelFn>>,
    }

    impl ComposerDialogHost for RecordingDialogHost {
        fn show_select_model(
            &self,
            provider: Option<String>,
            on_close: Option<DialogOnCloseFn>,
        ) {
            self.select_model_calls.lock().unwrap().push(provider);
            *self.last_on_close.lock().unwrap() = on_close;
        }

        fn show_connect_provider(
            &self,
            directory: String,
            on_pick_model: DialogOnPickModelFn,
        ) {
            self.connect_calls.lock().unwrap().push(directory);
            *self.last_on_pick_model.lock().unwrap() = Some(on_pick_model);
        }
    }

    #[derive(Default)]
    struct RecordingToastSink {
        toaster: Mutex<Toaster>,
        shown: Mutex<Vec<AppToastOptions>>,
        dismissed: Mutex<Vec<i64>>,
    }

    impl ComposerToastSink for RecordingToastSink {
        fn show(&self, options: AppToastOptions) -> i64 {
            self.shown.lock().unwrap().push(options.clone());
            self.toaster.lock().unwrap().show(options)
        }

        fn dismiss(&self, toast_id: i64) {
            self.dismissed.lock().unwrap().push(toast_id);
            let _ = self.toaster.lock().unwrap().dismiss(Some(toast_id));
        }
    }

    fn make_agent(name: &str) -> Agent {
        Agent {
            name: name.to_owned(),
            description: None,
            mode: AgentMode::Primary,
            native: None,
            hidden: None,
            top_p: None,
            temperature: None,
            color: None,
            permission: Vec::new(),
            model: None,
            variant: None,
            prompt: None,
            options: BTreeMap::new(),
            steps: None,
        }
    }

    fn make_model(provider_id: &str, id: &str, name: &str, variants: &[&str]) -> Model {
        let map = if variants.is_empty() {
            None
        } else {
            Some(
                variants
                    .iter()
                    .map(|&v| (v.to_owned(), BTreeMap::new()))
                    .collect(),
            )
        };
        Model {
            id: id.to_owned(),
            provider_id: provider_id.to_owned(),
            name: name.to_owned(),
            variants: map,
            ..Default::default()
        }
    }

    struct Fixture {
        command: CommandController,
        handle: ComposerCommandsHandle,
        local: LocalController,
        models: ModelsController,
        settings: SettingsModel,
        intelligence: crate::runtime::server::intelligence::IntelligenceSettings,
        dialog: Arc<RecordingDialogHost>,
        editor: Arc<HeadlessComposerEditorHost>,
        toasts: Arc<RecordingToastSink>,
    }

    fn make_fixture(reload_location: ConfigReloadFn) -> Fixture {
        let mut anthropic_models = BTreeMap::new();
        anthropic_models.insert(
            "claude-sonnet".to_owned(),
            make_model("anthropic", "claude-sonnet", "Claude Sonnet", &["low", "high"]),
        );
        anthropic_models.insert(
            "claude-haiku".to_owned(),
            make_model("anthropic", "claude-haiku", "Claude Haiku", &[]),
        );
        let mut openai_models = BTreeMap::new();
        openai_models.insert(
            "gpt-5".to_owned(),
            make_model("openai", "gpt-5", "GPT-5", &["medium"]),
        );

        let mut providers = BTreeMap::new();
        providers.insert(
            "anthropic".to_owned(),
            Provider {
                id: "anthropic".to_owned(),
                name: "Anthropic".to_owned(),
                models: anthropic_models,
                ..Default::default()
            },
        );
        providers.insert(
            "openai".to_owned(),
            Provider {
                id: "openai".to_owned(),
                name: "OpenAI".to_owned(),
                models: openai_models,
                ..Default::default()
            },
        );

        let data = Arc::new(StubLocalData {
            agents: Mutex::new(vec![make_agent("build"), make_agent("plan")]),
            providers: Mutex::new(providers),
            connected: Mutex::new(vec!["anthropic".to_owned(), "openai".to_owned()]),
        });

        let global_models = create_global_models(None);
        let data_for_models = Arc::clone(&data);
        let models_provider = ModelsProvider::new(ModelsProviderProps {
            directory: ModelsDirectory::Static(Some("/repo".to_owned())),
            connected_providers: Arc::new(move |_| data_for_models.providers_connected("/repo")),
            global_models,
        });
        let models = models_provider.controller().clone();

        let settings = SettingsModel::new(SettingsProviderProps::default());
        let intelligence = use_intelligence_settings(IntelligenceSettingsInput {
            scope: ServerScope::local(),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            fetch_status: Arc::new(|_| {
                Box::pin(async { Ok(json!({ "settings": { "enabled": false } })) })
            }),
        });
        let configured_model = use_configured_model(UseConfiguredModelInput {
            directory: Arc::new(|| "/repo".to_owned()),
            connection_status: Arc::new(|| ServerConnectionStatus::Connected),
            intelligence: intelligence.clone(),
            data: Arc::new(StubConfigData),
        });

        let local_provider = LocalProvider::new(LocalProviderProps {
            session_id: Arc::new(|| None),
            directory: Arc::new(|| "/repo".to_owned()),
            server_scope: ServerScope::local(),
            models: models.clone(),
            settings: settings.clone(),
            configured_model,
            data,
            event_source: None,
            persistence: None,
        });
        let local = local_provider.controller().clone();

        let language = LanguageContext::default();
        language.insert_messages([
            ("command.category.model", "Model"),
            ("command.category.agent", "Agent"),
            ("command.category.provider", "Provider"),
            ("command.category.server", "Server"),
            ("command.config.reload.pending", "Reloading configuration..."),
            ("command.config.reload.done", "Configuration reloaded"),
            ("command.config.reload.failed", "Reload failed"),
            ("dialog.model.favorite.empty", "No favorite models"),
        ]);

        let dialog = Arc::new(RecordingDialogHost::default());
        let editor = Arc::new(HeadlessComposerEditorHost::new(
            vec![EditorNode::Text("hello world".to_owned())],
            true,
            Some(CaretAnchor {
                child: Some(0),
                offset: 5,
            }),
        ));
        let toasts = Arc::new(RecordingToastSink::default());

        let mut command = CommandController::new();
        let handle = use_composer_commands(
            &mut command,
            ComposerCommandsInput {
                model: None,
                language,
                local: local.clone(),
                models: models.clone(),
                workspace_directory: Arc::new(|| "/repo".to_owned()),
                session_key: Arc::new(|| "local:ses_1".to_owned()),
                reload_location,
                dialog: Some(Arc::clone(&dialog) as Arc<dyn ComposerDialogHost>),
                editor: Some(Arc::clone(&editor) as Arc<dyn ComposerEditorHost>),
                toasts: Some(Arc::clone(&toasts) as Arc<dyn ComposerToastSink>),
            },
        );

        Fixture {
            command,
            handle,
            local,
            models,
            settings,
            intelligence,
            dialog,
            editor,
            toasts,
        }
    }

    #[test]
    fn registers_all_ten_composer_commands_with_expected_keybinds_slashes_and_when_guard() {
        let Fixture {
            mut command,
            handle,
            local,
            settings,
            dialog,
            editor,
            ..
        } = make_fixture(Arc::new(|| Box::pin(async { Ok(()) })));

        let options = command.registered();
        let ids: Vec<&str> = options.iter().map(|o| o.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "model.choose",
                "model.recent.next",
                "model.recent.previous",
                "model.favorite.next",
                "model.favorite.previous",
                "model.variant.cycle",
                "provider.connect",
                "config.reload",
                "agent.cycle",
                "agent.cycle.reverse",
            ]
        );

        let agent_cycle = options.iter().find(|o| o.id == "agent.cycle").unwrap();
        assert_eq!(agent_cycle.keybind.as_deref(), Some("mod+.,shift+tab"));
        assert_eq!(agent_cycle.slash.as_deref(), Some("agent"));
        assert_eq!(agent_cycle.category.as_deref(), Some("Agent"));

        let when = agent_cycle.when.as_ref().expect("when predicate");
        assert!(!when(&KeyboardEvent::new("Tab")));
        assert!(when(&KeyboardEvent::new(".")));

        // Agent commands disable dynamically based on settings visibility.
        settings.general().set_show_agent(false);
        assert!(
            command
                .registered()
                .iter()
                .find(|o| o.id == "agent.cycle")
                .unwrap()
                .disabled
                .unwrap_or(false)
        );
        settings.general().set_show_agent(true);
        assert!(
            !command
                .registered()
                .iter()
                .find(|o| o.id == "agent.cycle")
                .unwrap()
                .disabled
                .unwrap_or(true)
        );

        // Agent cycle moves forward and reverse.
        assert_eq!(local.agent().name().as_deref(), Some("build"));
        assert!(command.trigger("agent.cycle", None, None));
        assert_eq!(local.agent().name().as_deref(), Some("plan"));
        assert!(command.trigger("agent.cycle.reverse", None, None));
        assert_eq!(local.agent().name().as_deref(), Some("build"));

        // `model.choose` opens select dialog and restores editor focus + caret on close.
        assert!(command.trigger("model.choose", None, None));
        assert_eq!(*dialog.select_model_calls.lock().unwrap(), vec![None]);
        editor.set_focused(false);
        editor.set_anchor(Some(CaretAnchor {
            child: Some(0),
            offset: 0,
        }));
        let restore = dialog.last_on_close.lock().unwrap().take().unwrap();
        restore();
        assert!(editor.focused());
        assert_eq!(editor.focus_calls(), 1);
        assert_eq!(
            editor.anchor(),
            Some(CaretAnchor {
                child: Some(0),
                offset: 5
            })
        );

        // `provider.connect` passes workspace directory and chains onPickModel into DialogSelectModel.
        assert!(command.trigger("provider.connect", None, None));
        assert_eq!(*dialog.connect_calls.lock().unwrap(), vec!["/repo"]);
        let on_pick = dialog.last_on_pick_model.lock().unwrap().clone().unwrap();
        on_pick("openai".to_owned());
        assert_eq!(
            *dialog.select_model_calls.lock().unwrap(),
            vec![None, Some("openai".to_owned())]
        );

        handle.dispose(&mut command);
        assert!(command.registered().is_empty());
    }

    #[tokio::test]
    async fn cycles_recent_and_favorite_models_skipping_unavailable_and_toasting_empty_favorites() {
        let Fixture {
            command,
            local,
            models,
            intelligence,
            toasts,
            ..
        } = make_fixture(Arc::new(|| Box::pin(async { Ok(()) })));
        intelligence.fetch().await;

        let sonnet = ModelRef {
            provider_id: "anthropic".to_owned(),
            model_id: "claude-sonnet".to_owned(),
        };
        let gpt = ModelRef {
            provider_id: "openai".to_owned(),
            model_id: "gpt-5".to_owned(),
        };
        let unavailable = ModelRef {
            provider_id: "missing".to_owned(),
            model_id: "ghost".to_owned(),
        };

        // Empty favorites emits toast and does not change selection.
        assert!(command.trigger("model.favorite.next", None, None));
        assert_eq!(toasts.shown.lock().unwrap().len(), 1);
        assert_eq!(
            toasts.shown.lock().unwrap()[0].title.as_deref(),
            Some("No favorite models")
        );

        // Recent list includes an unavailable model which must be skipped.
        models.recent().push(&gpt);
        models.recent().push(&unavailable);
        models.recent().push(&sonnet);
        // Recent list is now [sonnet, unavailable, gpt].
        local.model().set(Some(ModelKey::from_ref(sonnet.clone())), false);
        assert!(command.trigger("model.recent.next", None, None));
        assert_eq!(local.model().current().unwrap().id(), "gpt-5");
        assert!(command.trigger("model.recent.previous", None, None));
        assert_eq!(local.model().current().unwrap().id(), "claude-sonnet");

        // Variant cycling delegates to model.variant().cycle() (BTreeMap orders "high" before "low").
        assert_eq!(local.model().variant().current(), None);
        assert!(command.trigger("model.variant.cycle", None, None));
        assert_eq!(local.model().variant().current().as_deref(), Some("high"));

        // Cycling favorites marks chosen model as recent (`recent: true`).
        models.favorite().set(&gpt, true);
        models.favorite().set(&unavailable, true);
        assert!(command.trigger("model.favorite.next", None, None));
        assert_eq!(local.model().current().unwrap().id(), "gpt-5");
        assert_eq!(models.recent().list()[0], gpt);
    }

    #[tokio::test]
    async fn config_reload_runs_state_machine_toasts_for_success_and_error() {
        let tx_slot: Arc<Mutex<Option<ReloadResultTx>>> = Arc::new(Mutex::new(None));
        let tx_for_cb = Arc::clone(&tx_slot);

        let Fixture {
            command,
            handle,
            toasts,
            ..
        } = make_fixture(Arc::new(move || {
                let (tx, rx) = oneshot::channel();
                *tx_for_cb.lock().unwrap() = Some(tx);
                Box::pin(async move { rx.await.unwrap_or_else(|_| Err(json!("canceled"))) })
            }));

        // First reload succeeds: loading toast shown, then dismissed, then success toast shown.
        assert!(command.trigger("config.reload", None, None));
        assert_eq!(handle.reload_state(), ConfigReloadState::Reloading { attempt: 1 });
        assert_eq!(toasts.shown.lock().unwrap().len(), 1);
        assert_eq!(toasts.shown.lock().unwrap()[0].variant, Some(ToastVariant::Loading));

        // Duplicate trigger while reloading is coalesced.
        assert!(command.trigger("config.reload", None, None));
        assert_eq!(toasts.shown.lock().unwrap().len(), 1);

        tx_slot.lock().unwrap().take().unwrap().send(Ok(())).unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        assert_eq!(handle.reload_state(), ConfigReloadState::Idle { issued: 1 });
        assert_eq!(toasts.dismissed.lock().unwrap().len(), 1);
        assert_eq!(toasts.shown.lock().unwrap().len(), 2);
        assert_eq!(toasts.shown.lock().unwrap()[1].variant, Some(ToastVariant::Success));

        // Second reload fails: formats server error in toast description.
        assert!(command.trigger("config.reload", None, None));
        tx_slot
            .lock()
            .unwrap()
            .take()
            .unwrap()
            .send(Err(json!({ "message": "Syntax error in opencode.json" })))
            .unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        assert_eq!(handle.reload_state(), ConfigReloadState::Idle { issued: 2 });
        let shown = toasts.shown.lock().unwrap();
        let last = shown.last().unwrap();
        assert_eq!(last.variant, Some(ToastVariant::Error));
        assert_eq!(last.title.as_deref(), Some("Reload failed"));
        assert_eq!(
            last.description.as_deref(),
            Some("Syntax error in opencode.json")
        );
    }
}
