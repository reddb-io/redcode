//! 1:1 port of `packages/app/src/composer/reasoning/dialog.tsx`.
//!
//! Headless services and dialog view-models for the reasoning mode picker
//! (`createReasoningModeServices` / `DialogReasoningMode`) and the System 1 /
//! System 2 intelligence inspection dialog (`createIntelligenceDialogServices` /
//! `DialogIntelligence`, Rule 6: no DOM/JSX; Rule 8: English-only).

use crate::composer::adapter::ComposerModelSelection;
use crate::composer::reasoning::options::{REASONING_CHOICES, reasoning_choice_key};
use crate::composer::reasoning::state::{
    ComposerReasoning, ComposerReasoningSnapshot, ReasoningChoice,
};
use crate::providers::models::models::{ListedModel, ModelKey, ModelsController};
use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::i18n::numbers::display_price_format;
use crate::runtime::react::dialog::use_native_dialog;
use crate::runtime::react::language::{SharedLanguage, shared_language};
use crate::runtime::react::source::{ReactiveSharedSource, shared_source};
use crate::runtime::server::errors::{ServerErrorValue, format_server_error};
use crate::schema::intelligence::{
    Decision, EffectiveSource, Evaluation, EvaluatorTransport, Operation, Reasoning,
    Status as IntelligenceStatus,
};
use crate::schema::model;
use crate::ui::context::dialog::DialogStack;
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::util::intelligence_label::{model_name, read_digest, transport_name};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

pub const INTELLIGENCE_HISTORY_LIMIT: usize = 30;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type BoolAccessorFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type VoidCallbackFn = Arc<dyn Fn() + Send + Sync>;
pub type ReasoningSnapshotAccessorFn = Arc<dyn Fn() -> ComposerReasoningSnapshot + Send + Sync>;
pub type SessionModeSetFn = Arc<dyn Fn(String, Option<Reasoning>) + Send + Sync>;
pub type CurrentModelAccessorFn = Arc<dyn Fn() -> Option<IntelligenceModelDisplay> + Send + Sync>;
pub type ModelLookupFn = Arc<dyn Fn(&ModelKey) -> Option<IntelligenceModelDisplay> + Send + Sync>;
pub type TimeFormatFn = Arc<dyn Fn(f64) -> String + Send + Sync>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeKeys {
    pub single: &'static str,
    pub observe: &'static str,
    pub dual: &'static str,
}

impl ModeKeys {
    pub const fn get(&self, mode: Reasoning) -> &'static str {
        match mode {
            Reasoning::Single => self.single,
            Reasoning::Observe => self.observe,
            Reasoning::Dual => self.dual,
        }
    }
}

pub const MODE_KEYS: ModeKeys = ModeKeys {
    single: "settings.models.reasoning.mode.single",
    observe: "settings.models.reasoning.mode.observe",
    dual: "settings.models.reasoning.mode.dual",
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceKeys {
    pub session: &'static str,
    pub flag: &'static str,
    pub config: &'static str,
    pub default: &'static str,
}

impl SourceKeys {
    pub const fn get(&self, source: EffectiveSource) -> &'static str {
        match source {
            EffectiveSource::Session => self.session,
            EffectiveSource::Flag => self.flag,
            EffectiveSource::Config => self.config,
            EffectiveSource::Default => self.default,
        }
    }
}

pub const SOURCE_KEYS: SourceKeys = SourceKeys {
    session: "settings.models.reasoning.source.session",
    flag: "settings.models.reasoning.source.flag",
    config: "settings.models.reasoning.source.config",
    default: "settings.models.reasoning.source.default",
};

pub const fn reasoning_choice_str(choice: ReasoningChoice) -> &'static str {
    match choice {
        ReasoningChoice::Default => "default",
        ReasoningChoice::Single => "single",
        ReasoningChoice::Observe => "observe",
        ReasoningChoice::Dual => "dual",
    }
}

pub fn parse_reasoning_choice(value: &str) -> Option<ReasoningChoice> {
    REASONING_CHOICES
        .into_iter()
        .find(|choice| reasoning_choice_str(*choice) == value)
}

const fn reasoning_str(mode: Reasoning) -> &'static str {
    match mode {
        Reasoning::Single => "single",
        Reasoning::Dual => "dual",
        Reasoning::Observe => "observe",
    }
}

const fn evaluator_transport_str(transport: EvaluatorTransport) -> &'static str {
    match transport {
        EvaluatorTransport::OpencodeZen => "opencode-zen",
        EvaluatorTransport::Openrouter => "openrouter",
        EvaluatorTransport::Typesafe => "typesafe",
        EvaluatorTransport::RedRouter => "red-router",
        EvaluatorTransport::CloudflareAiGateway => "cloudflare-ai-gateway",
        EvaluatorTransport::Vercel => "vercel",
        EvaluatorTransport::Vivgrid => "vivgrid",
        EvaluatorTransport::NanoGpt => "nano-gpt",
    }
}

const fn operation_str(operation: Operation) -> &'static str {
    match operation {
        Operation::ContextCuration => "context_curation",
        Operation::PromptClassification => "prompt_classification",
        Operation::ResponseQuality => "response_quality",
        Operation::ToolUsage => "tool_usage",
        Operation::TaskQuality => "task_quality",
        Operation::Todos => "todos",
        Operation::Plan => "plan",
        Operation::Feedback => "feedback",
        Operation::DesignCompletion => "design_completion",
        Operation::Compaction => "compaction",
        Operation::CompactNow => "compact_now",
        Operation::TaskCompletion => "task_completion",
        Operation::GoalCompletion => "goal_completion",
        Operation::SubagentBrief => "subagent_brief",
        Operation::SessionProgress => "session_progress",
        Operation::SubagentResult => "subagent_result",
        Operation::DesignTarget => "design_target",
        Operation::DesignAnalysis => "design_analysis",
        Operation::DesignSystemDetect => "design_system_detect",
        Operation::GoalCommand => "goal_command",
    }
}

const fn decision_str(decision: Decision) -> &'static str {
    match decision {
        Decision::Accepted => "accepted",
        Decision::NeedsRevision => "needs_revision",
        Decision::Inconclusive => "inconclusive",
        Decision::Unavailable => "unavailable",
    }
}

/// Formats an integer with English thousands grouping (mirrors `Number.toLocaleString("en")`).
pub fn format_integer_en(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + usize::from(negative));
    if negative {
        out.push('-');
    }
    let len = digits.len();
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Formats a UTC millisecond timestamp as English short time (`"2:05 PM"`, `"12:00 AM"`),
/// mirroring `new Date(created).toLocaleTimeString("en", { timeStyle: "short" })`.
pub fn format_short_time_en(timestamp_ms: f64) -> String {
    if !timestamp_ms.is_finite() {
        return String::new();
    }
    let total_minutes = ((timestamp_ms / 1000.0).floor() as i64).div_euclid(60);
    let day_minutes = total_minutes.rem_euclid(1440);
    let hour24 = day_minutes / 60;
    let minute = day_minutes % 60;
    let period = if hour24 < 12 { "AM" } else { "PM" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    format!("{hour12}:{minute:02} {period}")
}

fn format_server_error_with_language(
    error: &ServerErrorValue,
    language: &LanguageContext,
    fallback: &str,
) -> String {
    let translate = |key: &str, vars: Option<&BTreeMap<&str, String>>| {
        let params = vars.map(|map| {
            map.iter()
                .map(|(k, v)| ((*k).to_owned(), UiI18nParamValue::String(v.clone())))
                .collect::<UiI18nParams>()
        });
        language.t(key, params.as_ref())
    };
    format_server_error(error, Some(&translate), Some(fallback))
}

/// Headless native-dialog binding mirroring `useNativeDialog()` (`open()` + `close()`).
#[derive(Clone)]
pub struct NativeDialogHandle {
    pub open: BoolAccessorFn,
    pub close: VoidCallbackFn,
}

impl NativeDialogHandle {
    /// Marks layer `id` native in `stack` and wires `open()` / `close()` against that layer.
    pub fn from_stack(stack: Arc<Mutex<DialogStack>>, id: impl Into<String>) -> Self {
        let id = id.into();
        let _ = use_native_dialog(&mut stack.lock().unwrap(), &id);

        let open_stack = Arc::clone(&stack);
        let open_id = id.clone();
        let close_stack = stack;
        let close_id = id;

        Self {
            open: Arc::new(move || {
                let mut guard = open_stack.lock().unwrap();
                use_native_dialog(&mut guard, &open_id)
            }),
            close: Arc::new(move || {
                let _ = close_stack.lock().unwrap().close(Some(&close_id), 0);
            }),
        }
    }
}

/// One choice item rendered by `ReasoningModeDialog`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReasoningChoiceItem {
    pub id: ReasoningChoice,
    pub label: String,
}

/// Snapshot exposed by [`ReasoningModeServices::snapshot`].
#[derive(Clone)]
pub struct ReasoningModeSnapshot {
    pub language: SharedLanguage,
    pub open: bool,
    pub choice: ReasoningChoice,
    pub choices: Vec<ReasoningChoiceItem>,
}

/// Dependencies for [`create_reasoning_mode_services`] / [`DialogReasoningMode`].
#[derive(Clone)]
pub struct ReasoningModeServicesInput {
    pub reasoning: Arc<Mutex<ComposerReasoning>>,
    pub snapshot: ReasoningSnapshotAccessorFn,
    pub on_set_session_mode: Option<SessionModeSetFn>,
    pub dialog: NativeDialogHandle,
    pub language: LanguageContext,
}

/// Headless services returned by [`create_reasoning_mode_services`].
#[derive(Clone)]
pub struct ReasoningModeServices {
    pub snapshot: ReactiveSharedSource<ReasoningModeSnapshot>,
    reasoning: Arc<Mutex<ComposerReasoning>>,
    reasoning_snapshot: ReasoningSnapshotAccessorFn,
    on_set_session_mode: Option<SessionModeSetFn>,
    dialog: NativeDialogHandle,
}

impl ReasoningModeServices {
    pub fn select(&self, value: &str) {
        let Some(choice) = parse_reasoning_choice(value) else {
            return;
        };
        let snap = (self.reasoning_snapshot)();
        let pending = self.reasoning.lock().unwrap().set(&snap, choice);
        if let Some((session_id, mode)) = pending
            && let Some(ref on_set) = self.on_set_session_mode
        {
            on_set(session_id, mode);
        }
        (self.dialog.close)();
        self.snapshot.refresh();
    }

    pub fn close(&self) {
        (self.dialog.close)();
        self.snapshot.refresh();
    }
}

/// Creates headless services for the reasoning mode picker (`createReasoningModeServices`).
pub fn create_reasoning_mode_services(input: ReasoningModeServicesInput) -> ReasoningModeServices {
    let snap_reasoning = Arc::clone(&input.reasoning);
    let snap_source = Arc::clone(&input.snapshot);
    let snap_dialog = input.dialog.clone();
    let snap_language = input.language.clone();

    let snapshot = shared_source(move || {
        let reasoning_snap = (snap_source)();
        let choice = snap_reasoning.lock().unwrap().override_choice(&reasoning_snap);
        let choices = REASONING_CHOICES
            .into_iter()
            .map(|item| ReasoningChoiceItem {
                id: item,
                label: snap_language.t(reasoning_choice_key(item), None),
            })
            .collect();
        ReasoningModeSnapshot {
            language: shared_language(&snap_language),
            open: (snap_dialog.open)(),
            choice,
            choices,
        }
    });

    ReasoningModeServices {
        snapshot,
        reasoning: input.reasoning,
        reasoning_snapshot: input.snapshot,
        on_set_session_mode: input.on_set_session_mode,
        dialog: input.dialog,
    }
}

/// Headless wrapper mirroring `DialogReasoningMode` (Rule 6: no JSX).
#[derive(Clone)]
pub struct DialogReasoningMode {
    pub services: ReasoningModeServices,
}

impl DialogReasoningMode {
    pub fn new(props: ReasoningModeServicesInput) -> Self {
        Self {
            services: create_reasoning_mode_services(props),
        }
    }
}

/// Display pair (`provider.name`, `model.name`) used by [`create_intelligence_dialog_services`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntelligenceModelDisplay {
    pub provider_name: String,
    pub model_name: String,
}

impl IntelligenceModelDisplay {
    pub fn from_listed(model: &ListedModel) -> Self {
        Self {
            provider_name: model.provider.name.clone(),
            model_name: model.name.clone(),
        }
    }
}

/// Builds a [`ModelLookupFn`] backed by a [`ModelsController`].
pub fn model_lookup_from_controller(models: ModelsController) -> ModelLookupFn {
    Arc::new(move |key: &ModelKey| {
        models
            .find(key)
            .map(|found| IntelligenceModelDisplay::from_listed(&found))
    })
}

/// Builds a [`CurrentModelAccessorFn`] from a [`ComposerModelSelection`] and [`ModelsController`].
pub fn current_model_from_composer_selection(
    selection: ComposerModelSelection,
    models: ModelsController,
) -> CurrentModelAccessorFn {
    Arc::new(move || {
        let current = (selection.current)()?;
        let found = models.find(&ModelKey {
            provider_id: current.provider_id,
            model_id: current.id,
        })?;
        Some(IntelligenceModelDisplay::from_listed(&found))
    })
}

/// Async server API contract mirroring `server.api["server.intelligence"]`.
pub trait IntelligenceDialogApi: Send + Sync {
    fn status(
        &self,
        session_id: Option<&str>,
    ) -> BoxFuture<Result<IntelligenceStatus, ServerErrorValue>>;

    fn history(
        &self,
        session_id: &str,
        limit: usize,
    ) -> BoxFuture<Result<Vec<Evaluation>, ServerErrorValue>>;
}

/// Settled resource state mirroring Solid `createResource` (`pending` / `ready` / `errored`).
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DialogResourceState<T> {
    #[default]
    Loading,
    Ready(T),
    Error(ServerErrorValue),
}

impl<T> DialogResourceState<T> {
    pub fn latest(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            Self::Loading | Self::Error(_) => None,
        }
    }

    pub fn error(&self) -> Option<&ServerErrorValue> {
        match self {
            Self::Error(err) => Some(err),
            Self::Loading | Self::Ready(_) => None,
        }
    }
}

/// One key/value row in the intelligence status table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntelligenceDialogRow {
    pub name: String,
    pub value: String,
}

/// One formatted evaluation entry rendered in the intelligence history list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntelligenceDialogEvaluation {
    pub operation: String,
    pub created: String,
    pub detail: String,
}

/// Snapshot exposed by [`IntelligenceDialogServices::snapshot`].
#[derive(Clone)]
pub struct IntelligenceDialogSnapshot {
    pub language: SharedLanguage,
    pub open: bool,
    pub rows: Option<Vec<IntelligenceDialogRow>>,
    pub status: String,
    pub evaluations: Option<Vec<IntelligenceDialogEvaluation>>,
    pub history: String,
}

/// Dependencies for [`create_intelligence_dialog_services`] / [`DialogIntelligence`].
#[derive(Clone)]
pub struct IntelligenceDialogServicesInput {
    pub session_id: Option<String>,
    pub current_model: CurrentModelAccessorFn,
    pub lookup_model: ModelLookupFn,
    pub api: Arc<dyn IntelligenceDialogApi>,
    pub on_setup: VoidCallbackFn,
    pub dialog: NativeDialogHandle,
    pub language: LanguageContext,
    pub format_time: Option<TimeFormatFn>,
}

struct IntelligenceResources {
    status: DialogResourceState<IntelligenceStatus>,
    history: DialogResourceState<Vec<Evaluation>>,
}

/// Headless services returned by [`create_intelligence_dialog_services`].
#[derive(Clone)]
pub struct IntelligenceDialogServices {
    pub snapshot: ReactiveSharedSource<IntelligenceDialogSnapshot>,
    session_id: Option<String>,
    api: Arc<dyn IntelligenceDialogApi>,
    resources: Arc<Mutex<IntelligenceResources>>,
    dialog: NativeDialogHandle,
    on_setup: VoidCallbackFn,
}

impl IntelligenceDialogServices {
    /// Loads both `status` and `history` resources concurrently (matching `createResource`
    /// on dialog mount) and refreshes `snapshot`.
    pub async fn load(&self) {
        let status_fut = self.api.status(self.session_id.as_deref());
        let history_fut: BoxFuture<Result<Vec<Evaluation>, ServerErrorValue>> =
            match self.session_id.as_deref() {
                Some(id) => self.api.history(id, INTELLIGENCE_HISTORY_LIMIT),
                None => Box::pin(async { Ok(Vec::new()) }),
            };

        let (status_res, history_res) = tokio::join!(status_fut, history_fut);
        {
            let mut guard = self.resources.lock().unwrap();
            guard.status = match status_res {
                Ok(value) => DialogResourceState::Ready(value),
                Err(err) => DialogResourceState::Error(err),
            };
            guard.history = match history_res {
                Ok(items) => DialogResourceState::Ready(items),
                Err(err) => DialogResourceState::Error(err),
            };
        }
        self.snapshot.refresh();
    }

    pub fn set_status(&self, state: DialogResourceState<IntelligenceStatus>) {
        self.resources.lock().unwrap().status = state;
        self.snapshot.refresh();
    }

    pub fn set_history(&self, state: DialogResourceState<Vec<Evaluation>>) {
        self.resources.lock().unwrap().history = state;
        self.snapshot.refresh();
    }

    pub fn close(&self) {
        (self.dialog.close)();
        self.snapshot.refresh();
    }

    pub fn setup(&self) {
        (self.on_setup)();
    }
}

fn describe_model(
    language: &LanguageContext,
    lookup_model: &ModelLookupFn,
    model_ref: Option<&model::Ref>,
) -> String {
    let Some(reference) = model_ref else {
        return language.t("settings.models.reasoning.unset", None);
    };
    let found = lookup_model(&ModelKey {
        provider_id: reference.provider_id.as_str().to_owned(),
        model_id: reference.id.as_str().to_owned(),
    });
    match found {
        Some(item) => format!("{} · {}", item.provider_name, item.model_name),
        None => {
            let mut params = UiI18nParams::new();
            params.insert(
                "provider".to_owned(),
                UiI18nParamValue::String(reference.provider_id.as_str().to_owned()),
            );
            params.insert(
                "model".to_owned(),
                UiI18nParamValue::String(reference.id.as_str().to_owned()),
            );
            language.t("composer.reasoning.dialog.unavailableModel", Some(&params))
        }
    }
}

fn describe_s1(language: &LanguageContext, value: &IntelligenceStatus) -> String {
    if value.effective.reasoning == Reasoning::Single {
        return language.t("composer.reasoning.dialog.off", None);
    }
    let Some(ref evaluator) = value.settings.evaluator else {
        return language.t("settings.models.reasoning.unset", None);
    };
    format!(
        "{} · {}",
        transport_name(evaluator_transport_str(evaluator.transport)),
        model_name(evaluator.model.as_str())
    )
}

fn describe_source(language: &LanguageContext, value: &IntelligenceStatus) -> String {
    if value.effective.source == EffectiveSource::Flag {
        format!(
            "{} ({})",
            language.t(SOURCE_KEYS.flag, None),
            value.environment
        )
    } else {
        language.t(SOURCE_KEYS.get(value.effective.source), None)
    }
}

fn describe_selected_model(
    language: &LanguageContext,
    current_model: &CurrentModelAccessorFn,
) -> String {
    match current_model() {
        Some(model) => format!("{} · {}", model.provider_name, model.model_name),
        None => language.t("settings.models.reasoning.unset", None),
    }
}

fn format_evaluation_entry(
    language: &LanguageContext,
    format_time: &TimeFormatFn,
    evaluation: &Evaluation,
) -> IntelligenceDialogEvaluation {
    let cost_known = evaluation
        .usage
        .cost
        .map(|cost| display_price_format(cost.0, true));
    let cost_text = match cost_known {
        None => language.t("composer.reasoning.dialog.costUnknown", None),
        Some(known) if evaluation.usage.unpriced.is_some_and(|u| u.value() > 0) => {
            let mut params = UiI18nParams::new();
            params.insert("cost".to_owned(), UiI18nParamValue::String(known));
            language.t("composer.reasoning.dialog.costPartial", Some(&params))
        }
        Some(known) => known,
    };

    let mut detail_parts = Vec::new();
    let issues_joined = evaluation.issues.join(" · ");
    if !issues_joined.is_empty() {
        detail_parts.push(issues_joined);
    }
    if let Some(read) = read_digest(evaluation.read.as_ref()) {
        detail_parts.push(format!("read: {read}"));
    }
    let inner_detail = if detail_parts.is_empty() {
        evaluation.model.clone()
    } else {
        detail_parts.join(" · ")
    };

    let mut params = UiI18nParams::new();
    params.insert(
        "duration".to_owned(),
        UiI18nParamValue::String(format_integer_en(evaluation.duration.round() as i64)),
    );
    params.insert(
        "tokens".to_owned(),
        UiI18nParamValue::String(format_integer_en(
            evaluation.usage.input_tokens + evaluation.usage.output_tokens,
        )),
    );
    params.insert("cost".to_owned(), UiI18nParamValue::String(cost_text));
    params.insert("detail".to_owned(), UiI18nParamValue::String(inner_detail));

    let mode = evaluation.mode.unwrap_or(Reasoning::Dual);
    IntelligenceDialogEvaluation {
        operation: format!(
            "{} · {} · {}",
            operation_str(evaluation.operation),
            reasoning_str(mode),
            decision_str(evaluation.decision)
        ),
        created: format_time(evaluation.created),
        detail: language.t("composer.reasoning.dialog.evaluation", Some(&params)),
    }
}

/// Creates headless services for the intelligence inspection dialog
/// (`createIntelligenceDialogServices`).
pub fn create_intelligence_dialog_services(
    input: IntelligenceDialogServicesInput,
) -> IntelligenceDialogServices {
    let resources = Arc::new(Mutex::new(IntelligenceResources {
        status: DialogResourceState::Loading,
        history: DialogResourceState::Loading,
    }));

    let format_time: TimeFormatFn = input
        .format_time
        .unwrap_or_else(|| Arc::new(format_short_time_en));
    let snap_resources = Arc::clone(&resources);
    let snap_language = input.language.clone();
    let snap_dialog = input.dialog.clone();
    let snap_current_model = Arc::clone(&input.current_model);
    let snap_lookup_model = Arc::clone(&input.lookup_model);

    let snapshot = shared_source(move || {
        let (status_state, history_state) = {
            let guard = snap_resources.lock().unwrap();
            (guard.status.clone(), guard.history.clone())
        };

        let rows = status_state.latest().map(|value| {
            let fast_value = match value.settings.fast.as_ref() {
                Some(fast) => describe_model(&snap_language, &snap_lookup_model, Some(fast)),
                None => snap_language.t("settings.models.reasoning.fast.reuse", None),
            };
            vec![
                IntelligenceDialogRow {
                    name: snap_language.t("settings.models.reasoning.mode", None),
                    value: format!(
                        "{} · {}",
                        snap_language.t(MODE_KEYS.get(value.effective.reasoning), None),
                        describe_source(&snap_language, value)
                    ),
                },
                IntelligenceDialogRow {
                    name: snap_language.t("composer.reasoning.dialog.s2.current", None),
                    value: describe_selected_model(&snap_language, &snap_current_model),
                },
                IntelligenceDialogRow {
                    name: snap_language.t("settings.models.reasoning.principal", None),
                    value: describe_model(
                        &snap_language,
                        &snap_lookup_model,
                        value.settings.principal.as_ref(),
                    ),
                },
                IntelligenceDialogRow {
                    name: snap_language.t("settings.models.reasoning.fast", None),
                    value: fast_value,
                },
                IntelligenceDialogRow {
                    name: snap_language.t("settings.models.reasoning.evaluator", None),
                    value: describe_s1(&snap_language, value),
                },
            ]
        });

        let loading_text = format!(
            "{}{}",
            snap_language.t("common.loading", None),
            snap_language.t("common.loading.ellipsis", None)
        );

        let status = match status_state.error() {
            Some(err) => format_server_error_with_language(
                err,
                &snap_language,
                &snap_language.t("settings.models.reasoning.unavailable", None),
            ),
            None => loading_text.clone(),
        };

        let evaluations = history_state.latest().map(|items| {
            items
                .iter()
                .map(|evaluation| format_evaluation_entry(&snap_language, &format_time, evaluation))
                .collect()
        });

        let history = match history_state.error() {
            Some(err) => format_server_error_with_language(
                err,
                &snap_language,
                &snap_language.t("common.requestFailed", None),
            ),
            None => loading_text,
        };

        IntelligenceDialogSnapshot {
            language: shared_language(&snap_language),
            open: (snap_dialog.open)(),
            rows,
            status,
            evaluations,
            history,
        }
    });

    IntelligenceDialogServices {
        snapshot,
        session_id: input.session_id,
        api: input.api,
        resources,
        dialog: input.dialog,
        on_setup: input.on_setup,
    }
}

/// Headless wrapper mirroring `DialogIntelligence` (Rule 6: no JSX).
#[derive(Clone)]
pub struct DialogIntelligence {
    pub services: IntelligenceDialogServices,
}

impl DialogIntelligence {
    pub fn new(props: IntelligenceDialogServicesInput) -> Self {
        Self {
            services: create_intelligence_dialog_services(props),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::reasoning::state::create_composer_reasoning;
    use crate::schema::intelligence::{
        EffectiveReasoning, EvaluationUsage, Evaluator, NonEmptyText, NonNegativeFinite,
        OnboardingState, Settings as IntelligenceSettings,
    };
    use crate::schema::provider;
    use crate::schema::schema::NonNegativeInt;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("common.close", "Close"),
            ("common.loading", "Loading"),
            ("common.loading.ellipsis", "..."),
            ("common.requestFailed", "Request failed"),
            ("composer.reasoning.option.default", "Default"),
            ("composer.reasoning.option.single", "Single"),
            ("composer.reasoning.option.observe", "Observe"),
            ("composer.reasoning.option.dual", "Dual"),
            ("composer.reasoning.dialog.s2.current", "Current model"),
            ("composer.reasoning.dialog.off", "Off"),
            (
                "composer.reasoning.dialog.unavailableModel",
                "{{provider}} / {{model}} (unavailable)",
            ),
            ("composer.reasoning.dialog.costUnknown", "unknown"),
            ("composer.reasoning.dialog.costPartial", "{{cost}}+"),
            (
                "composer.reasoning.dialog.evaluation",
                "{{duration}}ms · {{tokens}} tok · {{cost}} · {{detail}}",
            ),
            ("settings.models.reasoning.mode", "Mode"),
            ("settings.models.reasoning.mode.single", "Single"),
            ("settings.models.reasoning.mode.observe", "Observe"),
            ("settings.models.reasoning.mode.dual", "Dual"),
            ("settings.models.reasoning.source.session", "Session"),
            ("settings.models.reasoning.source.flag", "Flag"),
            ("settings.models.reasoning.source.config", "Config"),
            ("settings.models.reasoning.source.default", "Default"),
            ("settings.models.reasoning.principal", "Principal"),
            ("settings.models.reasoning.fast", "Fast"),
            ("settings.models.reasoning.fast.reuse", "Reuse principal"),
            ("settings.models.reasoning.evaluator", "Evaluator"),
            ("settings.models.reasoning.unset", "Not set"),
            ("settings.models.reasoning.unavailable", "Unavailable"),
        ]);
        lang
    }

    struct StubIntelligenceApi {
        status_result: Mutex<Result<IntelligenceStatus, ServerErrorValue>>,
        history_result: Mutex<Result<Vec<Evaluation>, ServerErrorValue>>,
        history_calls: Mutex<Vec<(String, usize)>>,
    }

    impl IntelligenceDialogApi for StubIntelligenceApi {
        fn status(
            &self,
            _session_id: Option<&str>,
        ) -> BoxFuture<Result<IntelligenceStatus, ServerErrorValue>> {
            let res = self.status_result.lock().unwrap().clone();
            Box::pin(async move { res })
        }

        fn history(
            &self,
            session_id: &str,
            limit: usize,
        ) -> BoxFuture<Result<Vec<Evaluation>, ServerErrorValue>> {
            self.history_calls
                .lock()
                .unwrap()
                .push((session_id.to_owned(), limit));
            let res = self.history_result.lock().unwrap().clone();
            Box::pin(async move { res })
        }
    }

    fn sample_status(
        reasoning: Reasoning,
        source: EffectiveSource,
        evaluator: Option<Evaluator>,
    ) -> IntelligenceStatus {
        IntelligenceStatus {
            settings: IntelligenceSettings {
                enabled: true,
                reasoning: Some(reasoning),
                onboarding: OnboardingState::Completed,
                principal: Some(model::Ref {
                    id: model::ID::make("claude-sonnet"),
                    provider_id: provider::ID::make("anthropic"),
                    variant: None,
                    connection: None,
                }),
                fast: None,
                evaluator,
            },
            environment: "OPENCODE_REASONING=dual".to_owned(),
            observations: None,
            evaluators: Vec::new(),
            effective: EffectiveReasoning { reasoning, source },
            router: None,
        }
    }

    fn sample_evaluation(
        cost: Option<f64>,
        unpriced: Option<u64>,
        issues: Vec<String>,
        read: Option<serde_json::Value>,
    ) -> Evaluation {
        Evaluation {
            id: NonEmptyText("eval_1".to_owned()),
            fingerprint: NonEmptyText("fp_1".to_owned()),
            session_id: "ses_1".to_owned(),
            operation: Operation::ResponseQuality,
            kind: None,
            subject_id: None,
            candidate_id: None,
            attempt: None,
            mode: None,
            policy: "default".to_owned(),
            decision: Decision::NeedsRevision,
            model: "jev-mini".to_owned(),
            answers: BTreeMap::new(),
            issues,
            read,
            created: 1_700_000_000_000.0,
            duration: 1234.6,
            evaluator: None,
            usage: EvaluationUsage {
                input_tokens: 1_200,
                output_tokens: 345,
                cost: cost.map(NonNegativeFinite),
                unpriced: unpriced.map(|v| NonNegativeInt::new(v as i64).unwrap()),
            },
        }
    }

    #[test]
    fn reasoning_mode_services_lists_choices_ignores_invalid_and_closes_on_select() {
        let stack = Arc::new(Mutex::new(DialogStack::new()));
        let layer_id = stack
            .lock()
            .unwrap()
            .push(Some("reasoning-mode".to_owned()), None, None, None)
            .unwrap();
        let dialog = NativeDialogHandle::from_stack(Arc::clone(&stack), layer_id);

        let reasoning = Arc::new(Mutex::new(create_composer_reasoning()));
        let session_updates = Arc::new(Mutex::new(Vec::<(String, Option<Reasoning>)>::new()));
        let updates_cb = Arc::clone(&session_updates);

        // Draft mode: selecting a valid choice sets draft and closes dialog; invalid value is ignored.
        let draft_dialog = DialogReasoningMode::new(ReasoningModeServicesInput {
            reasoning: Arc::clone(&reasoning),
            snapshot: Arc::new(ComposerReasoningSnapshot::default),
            on_set_session_mode: Some(Arc::new(move |sid, mode| {
                updates_cb.lock().unwrap().push((sid, mode));
            })),
            dialog: dialog.clone(),
            language: test_language(),
        });

        let initial = draft_dialog.services.snapshot.get_snapshot();
        assert!(initial.open);
        assert_eq!(initial.choice, ReasoningChoice::Default);
        assert_eq!(initial.choices.len(), 4);
        assert_eq!(initial.choices[0].label, "Default");
        assert_eq!(initial.choices[3].label, "Dual");

        draft_dialog.services.select("bogus");
        assert!(draft_dialog.services.snapshot.get_snapshot().open);
        assert_eq!(
            draft_dialog.services.snapshot.get_snapshot().choice,
            ReasoningChoice::Default
        );

        draft_dialog.services.select("observe");
        let after = draft_dialog.services.snapshot.get_snapshot();
        assert!(!after.open);
        assert_eq!(after.choice, ReasoningChoice::Observe);
        assert!(session_updates.lock().unwrap().is_empty());

        // Session mode: selecting dispatches session mode callback.
        let session_layer = stack
            .lock()
            .unwrap()
            .push(Some("reasoning-session".to_owned()), None, None, None)
            .unwrap();
        let updates_cb2 = Arc::clone(&session_updates);
        let session_services = create_reasoning_mode_services(ReasoningModeServicesInput {
            reasoning,
            snapshot: Arc::new(|| ComposerReasoningSnapshot {
                session_id: Some("ses_42".to_owned()),
                ..Default::default()
            }),
            on_set_session_mode: Some(Arc::new(move |sid, mode| {
                updates_cb2.lock().unwrap().push((sid, mode));
            })),
            dialog: NativeDialogHandle::from_stack(Arc::clone(&stack), session_layer),
            language: test_language(),
        });
        session_services.select("dual");
        assert_eq!(
            *session_updates.lock().unwrap(),
            vec![("ses_42".to_owned(), Some(Reasoning::Dual))]
        );
    }

    #[tokio::test]
    async fn intelligence_dialog_services_formats_rows_evaluations_and_errors() {
        let stack = Arc::new(Mutex::new(DialogStack::new()));
        let layer_id = stack
            .lock()
            .unwrap()
            .push(Some("intelligence".to_owned()), None, None, None)
            .unwrap();
        let setup_calls = Arc::new(AtomicUsize::new(0));
        let setup_cb = Arc::clone(&setup_calls);

        let api = Arc::new(StubIntelligenceApi {
            status_result: Mutex::new(Ok(sample_status(
                Reasoning::Dual,
                EffectiveSource::Flag,
                Some(Evaluator {
                    transport: EvaluatorTransport::RedRouter,
                    base_url: NonEmptyText("https://router.example".to_owned()),
                    model: NonEmptyText("vendor/jev-mini".to_owned()),
                    credential_id: None,
                    endpoint: None,
                }),
            ))),
            history_result: Mutex::new(Ok(vec![
                sample_evaluation(
                    Some(0.0026),
                    Some(1),
                    vec!["missing tests".to_owned()],
                    Some(json!({ "workspace": "2 files" })),
                ),
                sample_evaluation(None, None, Vec::new(), None),
            ])),
            history_calls: Mutex::new(Vec::new()),
        });

        let dialog = DialogIntelligence::new(IntelligenceDialogServicesInput {
            session_id: Some("ses_99".to_owned()),
            current_model: Arc::new(|| {
                Some(IntelligenceModelDisplay {
                    provider_name: "Anthropic".to_owned(),
                    model_name: "Claude Opus".to_owned(),
                })
            }),
            lookup_model: Arc::new(|key| {
                (key.provider_id == "anthropic" && key.model_id == "claude-sonnet").then(|| {
                    IntelligenceModelDisplay {
                        provider_name: "Anthropic".to_owned(),
                        model_name: "Claude Sonnet".to_owned(),
                    }
                })
            }),
            api: api.clone(),
            on_setup: Arc::new(move || {
                setup_cb.fetch_add(1, Ordering::SeqCst);
            }),
            dialog: NativeDialogHandle::from_stack(Arc::clone(&stack), layer_id),
            language: test_language(),
            format_time: Some(Arc::new(|_| "10:30 AM".to_owned())),
        });

        // Before load completes, rows and evaluations are None and loading copy is shown.
        let loading_snap = dialog.services.snapshot.get_snapshot();
        assert!(loading_snap.open);
        assert!(loading_snap.rows.is_none());
        assert!(loading_snap.evaluations.is_none());
        assert_eq!(loading_snap.status, "Loading...");
        assert_eq!(loading_snap.history, "Loading...");

        dialog.services.load().await;
        assert_eq!(
            *api.history_calls.lock().unwrap(),
            vec![("ses_99".to_owned(), INTELLIGENCE_HISTORY_LIMIT)]
        );

        let ready = dialog.services.snapshot.get_snapshot();
        let rows = ready.rows.expect("status rows ready");
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].value, "Dual · Flag (OPENCODE_REASONING=dual)");
        assert_eq!(rows[1].value, "Anthropic · Claude Opus");
        assert_eq!(rows[2].value, "Anthropic · Claude Sonnet");
        assert_eq!(rows[3].value, "Reuse principal");
        assert_eq!(rows[4].value, "RedRouter · JEV mini");

        let evals = ready.evaluations.expect("evaluations ready");
        assert_eq!(evals.len(), 2);
        assert_eq!(evals[0].operation, "response_quality · dual · needs_revision");
        assert_eq!(evals[0].created, "10:30 AM");
        assert_eq!(
            evals[0].detail,
            "1,235ms · 1,545 tok · $0.003+ · missing tests · read: workspace: 2 files"
        );
        assert_eq!(
            evals[1].detail,
            "1,235ms · 1,545 tok · unknown · jev-mini"
        );

        // Setup and close invoke callbacks.
        dialog.services.setup();
        assert_eq!(setup_calls.load(Ordering::SeqCst), 1);
        dialog.services.close();
        assert!(!dialog.services.snapshot.get_snapshot().open);

        // Error state formats server errors with respective fallbacks.
        dialog.services.set_status(DialogResourceState::Error(
            ServerErrorValue::Text("offline".to_owned()),
        ));
        dialog.services.set_history(DialogResourceState::Error(
            ServerErrorValue::Json(json!(0)),
        ));
        let errored = dialog.services.snapshot.get_snapshot();
        assert!(errored.rows.is_none());
        assert_eq!(errored.status, "offline");
        assert!(errored.evaluations.is_none());
        assert_eq!(errored.history, "Request failed");
    }

    #[tokio::test]
    async fn draft_intelligence_skips_history_request_and_handles_single_mode_and_unavailable_model()
    {
        let api = Arc::new(StubIntelligenceApi {
            status_result: Mutex::new(Ok(sample_status(
                Reasoning::Single,
                EffectiveSource::Default,
                None,
            ))),
            history_result: Mutex::new(Ok(Vec::new())),
            history_calls: Mutex::new(Vec::new()),
        });

        let services = create_intelligence_dialog_services(IntelligenceDialogServicesInput {
            session_id: None,
            current_model: Arc::new(|| None),
            lookup_model: Arc::new(|_| None),
            api: api.clone(),
            on_setup: Arc::new(|| {}),
            dialog: NativeDialogHandle {
                open: Arc::new(|| true),
                close: Arc::new(|| {}),
            },
            language: test_language(),
            format_time: None,
        });

        services.load().await;
        assert!(api.history_calls.lock().unwrap().is_empty());

        let snap = services.snapshot.get_snapshot();
        let rows = snap.rows.expect("rows");
        assert_eq!(rows[0].value, "Single · Default");
        assert_eq!(rows[1].value, "Not set");
        assert_eq!(rows[2].value, "anthropic / claude-sonnet (unavailable)");
        assert_eq!(rows[4].value, "Off");
        assert_eq!(snap.evaluations, Some(Vec::new()));
    }

    #[test]
    fn formats_integers_and_utc_short_times() {
        assert_eq!(format_integer_en(0), "0");
        assert_eq!(format_integer_en(999), "999");
        assert_eq!(format_integer_en(1_234_567), "1,234,567");
        assert_eq!(format_integer_en(-12_345), "-12,345");
        assert_eq!(format_short_time_en(0.0), "12:00 AM");
        assert_eq!(format_short_time_en((14 * 60 + 5) as f64 * 60_000.0), "2:05 PM");
    }
}
