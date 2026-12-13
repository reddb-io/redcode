//! 1:1 port of `packages/app/src/providers/connect/controller.ts`.

use crate::runtime::i18n::language::LanguageContext;
use crate::runtime::platform::platform::PlatformKind;
use crate::runtime::server::errors::{ServerErrorValue, Translator, format_server_error};
use crate::schema::form::{self, Answer as FormAnswer, Field as FormField, WhenOp, WhenValue};
use crate::schema::integration::{
    Attempt, AttemptID, AttemptMode, AttemptStatus, CommandAttempt, CommandAttemptStatus,
    CommandMethod, ExternalMethod, Info as IntegrationInfo, KeyMethod, Method as IntegrationMethod,
    OAuthMethod,
};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::util::integration_connections::connect_methods;
use crate::workspaces::location::LocationRef;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;
use url::Url;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type ProviderAccessorFn = Arc<dyn Fn() -> String + Send + Sync>;
pub type DirectoryAccessorFn = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type CompleteCallbackFn = Arc<dyn Fn() + Send + Sync>;
pub type AutoSelectFn = Arc<dyn Fn(&[ProviderConnectMethod]) -> Option<usize> + Send + Sync>;
pub type ActiveCheckFn = Arc<dyn Fn() -> bool + Send + Sync>;
pub type PrepareFn = Arc<dyn Fn(ActiveCheckFn) -> BoxFuture<bool> + Send + Sync>;

/// Any integration connection method except `"env"` (`Exclude<IntegrationMethod, { type: "env" }>`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProviderConnectMethod {
    Oauth(OAuthMethod),
    Command(CommandMethod),
    Key(KeyMethod),
    External(ExternalMethod),
}

impl ProviderConnectMethod {
    pub fn from_integration_method(method: IntegrationMethod) -> Option<Self> {
        match method {
            IntegrationMethod::Oauth(m) => Some(Self::Oauth(m)),
            IntegrationMethod::Command(m) => Some(Self::Command(m)),
            IntegrationMethod::Key(m) => Some(Self::Key(m)),
            IntegrationMethod::External(m) => Some(Self::External(m)),
            IntegrationMethod::Env(_) => None,
        }
    }

    pub fn method_type(&self) -> &'static str {
        match self {
            Self::Oauth(_) => "oauth",
            Self::Command(_) => "command",
            Self::Key(_) => "key",
            Self::External(_) => "external",
        }
    }

    pub fn form(&self) -> Option<&[FormField]> {
        match self {
            Self::Oauth(m) => m.form.as_deref(),
            Self::Key(m) => m.form.as_deref(),
            Self::External(m) => m.form.as_deref(),
            Self::Command(_) => None,
        }
    }
}

/// A method's form; a command method runs a login CLI and asks nothing first.
pub fn method_form(method: Option<&ProviderConnectMethod>) -> Option<&[FormField]> {
    method.and_then(ProviderConnectMethod::form)
}

/// OpenCode Go and OpenCode Zen both bill through the OpenCode Console, so the
/// Console sign-in is the connection method for both providers.
pub const CONSOLE_INTEGRATION: &str = "opencode";

pub const CONSOLE_PROVIDERS: [&str; 2] = ["opencode", "opencode-go"];

pub fn console_integration(provider: &str) -> &str {
    if CONSOLE_PROVIDERS.contains(&provider) {
        CONSOLE_INTEGRATION
    } else {
        provider
    }
}

#[allow(clippy::type_complexity)]
fn field_hidden_default_when(
    field: &FormField,
) -> Option<(&str, bool, Option<form::Value>, Option<&[form::When]>)> {
    match field {
        FormField::External(_) => None,
        FormField::String(f) => Some((
            f.key.as_str(),
            f.hidden.unwrap_or(false),
            f.default.clone().map(form::Value::String),
            f.when.as_deref(),
        )),
        FormField::Number(f) | FormField::Integer(f) => Some((
            f.key.as_str(),
            f.hidden.unwrap_or(false),
            f.default.map(form::Value::Number),
            f.when.as_deref(),
        )),
        FormField::Boolean(f) => Some((
            f.key.as_str(),
            f.hidden.unwrap_or(false),
            f.default.map(form::Value::Bool),
            f.when.as_deref(),
        )),
        FormField::Multiselect(f) => Some((
            f.key.as_str(),
            f.hidden.unwrap_or(false),
            f.default.clone().map(form::Value::List),
            f.when.as_deref(),
        )),
    }
}

fn field_is_visible(field: &FormField) -> bool {
    match field {
        FormField::External(_) => true,
        FormField::String(f) => !f.hidden.unwrap_or(false),
        FormField::Number(f) | FormField::Integer(f) => !f.hidden.unwrap_or(false),
        FormField::Boolean(f) => !f.hidden.unwrap_or(false),
        FormField::Multiselect(f) => !f.hidden.unwrap_or(false),
    }
}

fn value_matches_when(actual: &form::Value, expected: &WhenValue) -> bool {
    match (actual, expected) {
        (form::Value::Bool(a), WhenValue::Bool(b)) => a == b,
        (form::Value::Number(a), WhenValue::Number(b)) => a == b,
        (form::Value::String(a), WhenValue::String(b)) => a == b,
        (form::Value::List(items), WhenValue::String(b)) => items.iter().any(|item| item == b),
        _ => false,
    }
}

/// Computes default answers for hidden fields whose `when` conditions are satisfied.
pub fn provider_form_defaults(fields: Option<&[FormField]>) -> FormAnswer {
    let mut answer = FormAnswer::new();
    let Some(fields) = fields else {
        return answer;
    };

    for field in fields {
        let Some((key, hidden, Some(default_val), when)) = field_hidden_default_when(field) else {
            continue;
        };
        if !hidden {
            continue;
        }

        let active = when.unwrap_or(&[]).iter().all(|condition| {
            let Some(actual) = answer.get(&condition.key) else {
                return false;
            };
            let equal = value_matches_when(actual, &condition.value);
            match condition.op {
                WhenOp::Eq => equal,
                WhenOp::Neq => !equal,
            }
        });

        if !active {
            continue;
        }

        answer.insert(key.to_owned(), default_val);
    }

    answer
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderAuthState {
    Pending,
    Waiting,
    Refreshing,
    Ready,
    Error,
    Form,
}

/// Host services required by [`create_provider_connection_controller`].
pub trait ProviderConnectionHost: Send + Sync + 'static {
    fn get_integration(
        &self,
        integration_id: String,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<Option<IntegrationInfo>, ServerErrorValue>>;

    fn connect_command(
        &self,
        integration_id: String,
        method_id: String,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<CommandAttempt, ServerErrorValue>>;

    fn command_status(
        &self,
        integration_id: String,
        attempt_id: AttemptID,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<CommandAttemptStatus, ServerErrorValue>>;

    fn cancel_command(
        &self,
        integration_id: String,
        attempt_id: AttemptID,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn connect_external(
        &self,
        integration_id: String,
        method_id: String,
        answer: Option<FormAnswer>,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn connect_key(
        &self,
        integration_id: String,
        key: String,
        answer: Option<FormAnswer>,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn connect_oauth(
        &self,
        integration_id: String,
        method_id: String,
        answer: Option<FormAnswer>,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<Attempt, ServerErrorValue>>;

    fn oauth_status(
        &self,
        integration_id: String,
        attempt_id: AttemptID,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<AttemptStatus, ServerErrorValue>>;

    fn complete_oauth(
        &self,
        integration_id: String,
        attempt_id: AttemptID,
        code: String,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn cancel_oauth(
        &self,
        integration_id: String,
        attempt_id: AttemptID,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn invalidate_integration(&self, location: Option<&LocationRef>);
    fn invalidate_provider(&self, location: Option<&LocationRef>);
    fn invalidate_model(&self, location: Option<&LocationRef>);

    fn sync_integration(
        &self,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn sync_provider(
        &self,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn sync_model(&self, location: Option<LocationRef>) -> BoxFuture<Result<(), ServerErrorValue>>;

    fn platform_kind(&self) -> PlatformKind;

    fn window_id(&self) -> Option<String> {
        None
    }

    fn open_browser(&self, _url: &str) -> Option<BoxFuture<Result<bool, String>>> {
        None
    }

    fn open_external(&self, url: &str) -> Result<(), String>;
}

/// Options accepted by [`create_provider_connection_controller`].
pub struct ProviderConnectionOptions<H: ProviderConnectionHost> {
    pub provider: ProviderAccessorFn,
    /// Integration that stores API keys when it differs from the one that lists methods and runs OAuth.
    pub key_provider: Option<ProviderAccessorFn>,
    pub directory: DirectoryAccessorFn,
    pub on_complete: CompleteCallbackFn,
    /// Picks the method to start without asking when the integration exposes several.
    pub auto_select: Option<AutoSelectFn>,
    /// Runs after the catalogs refresh; returning `false` keeps the dialog on a retryable error.
    pub prepare: Option<PrepareFn>,
    pub poll_interval_ms: Option<u64>,
    pub language: LanguageContext,
    pub host: Arc<H>,
}

struct IntegrationStore {
    loading: bool,
    latest: Option<IntegrationInfo>,
}

#[derive(Default)]
struct ConnectionStore {
    method_index: Option<usize>,
    authorization: Option<Attempt>,
    form_answer: Option<FormAnswer>,
    state: Option<ProviderAuthState>,
    error: Option<String>,
    output: Option<String>,
    auto: bool,
    connected: bool,
    browser_failed: bool,
    status_failed: bool,
}

#[derive(Default)]
struct PollingState {
    generation: u64,
    timer: Option<JoinHandle<()>>,
    disposed: bool,
    attempt: Option<Attempt>,
    command: Option<CommandAttempt>,
}

enum Action {
    MethodSelect { index: usize },
    MethodReset,
    AuthForm,
    AuthAnswer { answer: Option<FormAnswer> },
    AuthPending,
    AuthWaiting { authorization: Attempt },
    AuthCommand { output: String },
    AuthError { error: String },
}

struct ControllerInner<H: ProviderConnectionHost> {
    provider: ProviderAccessorFn,
    key_provider: Option<ProviderAccessorFn>,
    directory: DirectoryAccessorFn,
    on_complete: CompleteCallbackFn,
    auto_select: Option<AutoSelectFn>,
    prepare: Option<PrepareFn>,
    poll_interval_ms: Option<u64>,
    language: LanguageContext,
    host: Arc<H>,
    integration: Mutex<IntegrationStore>,
    store: Mutex<ConnectionStore>,
    polling: Mutex<PollingState>,
}

impl<H: ProviderConnectionHost> Drop for ControllerInner<H> {
    fn drop(&mut self) {
        if let Ok(mut polling) = self.polling.lock()
            && let Some(handle) = polling.timer.take()
        {
            handle.abort();
        }
    }
}

fn format_error(
    language: &LanguageContext,
    error: &ServerErrorValue,
    fallback: Option<&str>,
) -> String {
    let translate = |key: &str, vars: Option<&BTreeMap<&str, String>>| -> String {
        let params = vars.map(|map| {
            map.iter()
                .map(|(k, v)| ((*k).to_owned(), UiI18nParamValue::String(v.clone())))
                .collect::<UiI18nParams>()
        });
        language.t(key, params.as_ref())
    };
    let translator: Translator<'_> = &translate;
    format_server_error(error, Some(translator), fallback)
}

fn rewrite_console_desktop_url(raw_url: &str, window_id: &str) -> Result<String, ServerErrorValue> {
    let mut parsed = Url::parse(raw_url).map_err(|err| ServerErrorValue::Error {
        message: err.to_string(),
        cause: None,
    })?;
    let mut pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| k != "client_id" && k != "return_window")
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    pairs.push(("client_id".to_owned(), "opencode-desktop".to_owned()));
    pairs.push(("return_window".to_owned(), window_id.to_owned()));
    {
        let mut serializer = parsed.query_pairs_mut();
        serializer.clear();
        for (k, v) in pairs {
            serializer.append_pair(&k, &v);
        }
    }
    Ok(parsed.to_string())
}

fn spawn_detached(fut: BoxFuture<Result<(), ServerErrorValue>>) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let _ = fut.await;
        });
    }
}

/// Auth sub-controller exposed at [`ProviderConnectionController::auth`].
pub struct ProviderConnectionAuth<H: ProviderConnectionHost> {
    controller: ProviderConnectionController<H>,
}

impl<H: ProviderConnectionHost> Clone for ProviderConnectionAuth<H> {
    fn clone(&self) -> Self {
        Self {
            controller: self.controller.clone(),
        }
    }
}

impl<H: ProviderConnectionHost> ProviderConnectionAuth<H> {
    pub fn state(&self) -> Option<ProviderAuthState> {
        self.controller.inner.store.lock().unwrap().state
    }

    pub fn error(&self) -> Option<String> {
        self.controller.inner.store.lock().unwrap().error.clone()
    }

    pub async fn select(&self, index: usize, answer: Option<FormAnswer>) {
        self.controller.select(index, answer).await;
    }

    pub fn reset(&self) {
        self.controller.reset();
    }

    pub async fn retry(&self) {
        self.controller.retry().await;
    }

    pub async fn open(&self) {
        self.controller.open().await;
    }

    pub async fn refresh(&self) {
        self.controller.finish().await;
    }

    pub async fn connect_key(&self, key: String) -> Result<(), ServerErrorValue> {
        self.controller.connect_key(key).await
    }

    pub async fn complete_code(&self, code: String) -> Option<String> {
        self.controller.complete_code(code).await
    }
}

/// Headless provider connection state machine returned by [`create_provider_connection_controller`].
pub struct ProviderConnectionController<H: ProviderConnectionHost> {
    inner: Arc<ControllerInner<H>>,
}

impl<H: ProviderConnectionHost> Clone for ProviderConnectionController<H> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<H: ProviderConnectionHost> ProviderConnectionController<H> {
    fn location(&self) -> Option<LocationRef> {
        (self.inner.directory)()
            .filter(|dir| !dir.is_empty())
            .map(|directory| LocationRef {
                directory,
                workspace_id: None,
            })
    }

    fn is_console(&self) -> bool {
        (self.inner.provider)() == CONSOLE_INTEGRATION
    }

    fn dispatch(&self, action: Action) {
        let mut draft = self.inner.store.lock().unwrap();
        match action {
            Action::MethodSelect { index } => {
                draft.method_index = Some(index);
                draft.authorization = None;
                draft.form_answer = None;
                draft.state = None;
                draft.error = None;
                draft.output = None;
                draft.connected = false;
                draft.browser_failed = false;
                draft.status_failed = false;
            }
            Action::MethodReset => {
                draft.method_index = None;
                draft.authorization = None;
                draft.form_answer = None;
                draft.state = None;
                draft.error = None;
                draft.output = None;
                draft.connected = false;
                draft.browser_failed = false;
                draft.status_failed = false;
            }
            Action::AuthForm => {
                draft.state = Some(ProviderAuthState::Form);
                draft.error = None;
            }
            Action::AuthAnswer { answer } => {
                draft.form_answer = answer;
                draft.state = None;
                draft.error = None;
            }
            Action::AuthPending => {
                draft.state = Some(ProviderAuthState::Pending);
                draft.error = None;
            }
            Action::AuthWaiting { authorization } => {
                draft.state = Some(ProviderAuthState::Waiting);
                draft.authorization = Some(authorization);
                draft.error = None;
            }
            Action::AuthCommand { output } => {
                draft.state = Some(ProviderAuthState::Waiting);
                draft.output = Some(output);
                draft.error = None;
            }
            Action::AuthError { error } => {
                draft.state = Some(ProviderAuthState::Error);
                draft.error = Some(error);
            }
        }
    }

    fn cancel_attempt(&self) {
        let (attempt, command) = {
            let mut polling = self.inner.polling.lock().unwrap();
            (polling.attempt.take(), polling.command.take())
        };
        let provider = (self.inner.provider)();
        let location = self.location();

        if let Some(cmd) = command {
            spawn_detached(self.inner.host.cancel_command(
                provider.clone(),
                cmd.attempt_id,
                location.clone(),
            ));
        }

        if let Some(att) = attempt {
            spawn_detached(
                self.inner
                    .host
                    .cancel_oauth(provider, att.attempt_id, location),
            );
        }
    }

    fn cancel_polling(&self) -> u64 {
        let mut polling = self.inner.polling.lock().unwrap();
        polling.generation += 1;
        if let Some(handle) = polling.timer.take() {
            handle.abort();
        }
        polling.generation
    }

    fn is_stale(&self, generation: u64) -> bool {
        let polling = self.inner.polling.lock().unwrap();
        polling.disposed || generation != polling.generation
    }

    fn auto_index(&self) -> Option<usize> {
        if self.loading() {
            return None;
        }
        let values = self.methods();
        if values.len() == 1 {
            return Some(0);
        }
        self.inner
            .auto_select
            .as_ref()
            .and_then(|picker| picker(&values))
    }

    /// Loads integration metadata without running auto-selection yet.
    pub async fn load_integration(&self) {
        let provider = (self.inner.provider)();
        let directory = (self.inner.directory)();
        {
            let mut integ = self.inner.integration.lock().unwrap();
            integ.loading = true;
            integ.latest = None;
        }

        let latest = self
            .inner
            .host
            .get_integration(provider.clone(), self.location())
            .await
            .ok()
            .flatten();

        if self.inner.polling.lock().unwrap().disposed {
            return;
        }
        if provider != (self.inner.provider)() || directory != (self.inner.directory)() {
            return;
        }

        let mut integ = self.inner.integration.lock().unwrap();
        integ.loading = false;
        integ.latest = latest;
    }

    /// Runs the auto-select effect if an index is ready and auto-selection has not already fired.
    pub async fn apply_auto_select(&self) {
        let Some(index) = self.auto_index() else {
            return;
        };
        {
            let mut store = self.inner.store.lock().unwrap();
            if store.auto {
                return;
            }
            store.auto = true;
        }
        self.select(index, None).await;
    }

    /// Loads integration metadata and runs auto-selection (mirroring the initial Solid effects).
    pub async fn load(&self) {
        self.load_integration().await;
        self.apply_auto_select().await;
    }

    /// Disposes the controller, cancelling any in-flight poll timer and open server attempt.
    pub fn dispose(&self) {
        {
            let mut polling = self.inner.polling.lock().unwrap();
            polling.disposed = true;
        }
        self.cancel_polling();
        self.cancel_attempt();
    }

    pub fn loading(&self) -> bool {
        self.inner.integration.lock().unwrap().loading
    }

    pub fn integration(&self) -> Option<IntegrationInfo> {
        self.inner.integration.lock().unwrap().latest.clone()
    }

    /// Sign-ins and login commands first and keys last, the order the TUI offers them in.
    pub fn methods(&self) -> Vec<ProviderConnectMethod> {
        let latest = self.inner.integration.lock().unwrap().latest.clone();
        let values: Vec<ProviderConnectMethod> = latest
            .as_ref()
            .map(|info| {
                connect_methods(&info.methods, |m| match m {
                    IntegrationMethod::Oauth(_) => "oauth",
                    IntegrationMethod::Command(_) => "command",
                    IntegrationMethod::Key(_) => "key",
                    IntegrationMethod::External(_) => "external",
                    IntegrationMethod::Env(_) => "env",
                })
                .into_iter()
                .filter_map(ProviderConnectMethod::from_integration_method)
                .collect()
            })
            .unwrap_or_default();

        if !values.is_empty() {
            return values;
        }

        vec![ProviderConnectMethod::Key(KeyMethod {
            label: Some(self.inner.language.t("provider.connect.method.apiKey", None)),
            form: None,
        })]
    }

    pub fn current_method(&self) -> Option<ProviderConnectMethod> {
        let index = self.method_index()?;
        self.methods().into_iter().nth(index)
    }

    pub fn method_index(&self) -> Option<usize> {
        self.inner.store.lock().unwrap().method_index
    }

    pub fn authorization(&self) -> Option<Attempt> {
        self.inner.store.lock().unwrap().authorization.clone()
    }

    pub fn output(&self) -> Option<String> {
        self.inner.store.lock().unwrap().output.clone()
    }

    pub fn browser_failed(&self) -> bool {
        self.inner.store.lock().unwrap().browser_failed
    }

    /// True while nothing useful can be shown yet: the integration is loading, a method is
    /// about to be picked automatically, the authorization request is in flight, or an external
    /// method, which has no view of its own, is refreshing the catalogs after saving.
    pub fn busy(&self) -> bool {
        if self.loading() {
            return true;
        }
        let (method_index, auto, state) = {
            let store = self.inner.store.lock().unwrap();
            (store.method_index, store.auto, store.state)
        };
        if method_index.is_none() && !auto && self.auto_index().is_some() {
            return true;
        }
        if state == Some(ProviderAuthState::Pending) {
            return true;
        }
        state == Some(ProviderAuthState::Refreshing)
            && matches!(self.current_method(), Some(ProviderConnectMethod::External(_)))
    }

    pub fn auth(&self) -> ProviderConnectionAuth<H> {
        ProviderConnectionAuth {
            controller: self.clone(),
        }
    }

    async fn finish(&self) {
        let generation = self.cancel_polling();
        {
            let mut polling = self.inner.polling.lock().unwrap();
            polling.attempt = None;
            polling.command = None;
        }

        {
            let mut store = self.inner.store.lock().unwrap();
            store.connected = true;
            store.state = Some(ProviderAuthState::Refreshing);
            store.error = None;
        }

        let location = self.location();
        self.inner.host.invalidate_integration(location.as_ref());
        self.inner.host.invalidate_provider(location.as_ref());
        self.inner.host.invalidate_model(location.as_ref());

        let sync_integration = self.inner.host.sync_integration(location.clone());
        let sync_provider = self.inner.host.sync_provider(location.clone());
        let sync_model = self.inner.host.sync_model(location);

        let refreshed = tokio::try_join!(sync_integration, sync_provider, sync_model).is_ok();

        if self.is_stale(generation) {
            return;
        }

        let prepared = if refreshed {
            if let Some(ref prepare) = self.inner.prepare {
                let controller = self.clone();
                let active: ActiveCheckFn = Arc::new(move || !controller.is_stale(generation));
                prepare(active).await
            } else {
                true
            }
        } else {
            false
        };

        if self.is_stale(generation) {
            return;
        }

        if !prepared && self.inner.prepare.is_some() {
            self.dispatch(Action::AuthError {
                error: self
                    .inner
                    .language
                    .t("provider.connect.console.refreshFailed", None),
            });
            return;
        }

        self.inner.store.lock().unwrap().state = Some(ProviderAuthState::Ready);
        (self.inner.on_complete)();
    }

    fn poll_oauth(&self, authorization: Attempt, generation: u64) -> BoxFuture<()> {
        let controller = self.clone();
        Box::pin(async move {
            if controller.is_stale(generation) {
                return;
            }
            let result = controller
                .inner
                .host
                .oauth_status(
                    (controller.inner.provider)(),
                    authorization.attempt_id.clone(),
                    controller.location(),
                )
                .await;

            if controller.is_stale(generation) {
                return;
            }

            let status = match result {
                Ok(status) => status,
                Err(error) => {
                    controller.inner.store.lock().unwrap().status_failed = true;
                    let message = if controller.is_console() {
                        controller
                            .inner
                            .language
                            .t("provider.connect.console.statusFailed", None)
                    } else {
                        format_error(&controller.inner.language, &error, None)
                    };
                    controller.dispatch(Action::AuthError { error: message });
                    return;
                }
            };

            match status {
                AttemptStatus::Complete { .. } => {
                    controller.finish().await;
                }
                AttemptStatus::Failed { message, .. } => {
                    controller.inner.polling.lock().unwrap().attempt = None;
                    let translated = if controller.is_console() && message.contains("expired_token")
                    {
                        controller
                            .inner
                            .language
                            .t("provider.connect.console.expired", None)
                    } else if controller.is_console() && message.contains("access_denied") {
                        controller
                            .inner
                            .language
                            .t("provider.connect.console.denied", None)
                    } else {
                        message
                    };
                    controller.dispatch(Action::AuthError { error: translated });
                }
                AttemptStatus::Expired { .. } => {
                    controller.inner.polling.lock().unwrap().attempt = None;
                    let key = if controller.is_console() {
                        "provider.connect.console.expired"
                    } else {
                        "provider.connect.oauth.expired"
                    };
                    controller.dispatch(Action::AuthError {
                        error: controller.inner.language.t(key, None),
                    });
                }
                AttemptStatus::Pending { .. } => {
                    let delay_ms = controller.inner.poll_interval_ms.unwrap_or(1_000);
                    controller.schedule_oauth_poll(authorization, generation, delay_ms);
                }
            }
        })
    }

    fn schedule_oauth_poll(&self, authorization: Attempt, generation: u64, delay_ms: u64) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let mut polling = self.inner.polling.lock().unwrap();
        if polling.disposed || generation != polling.generation {
            return;
        }
        if let Some(prev) = polling.timer.take() {
            prev.abort();
        }
        let controller = self.clone();
        polling.timer = Some(rt.spawn(async move {
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            controller.poll_oauth(authorization, generation).await;
        }));
    }

    fn poll_command(&self, attempt: CommandAttempt, generation: u64) -> BoxFuture<()> {
        let controller = self.clone();
        Box::pin(async move {
            if controller.is_stale(generation) {
                return;
            }
            let result = controller
                .inner
                .host
                .command_status(
                    (controller.inner.provider)(),
                    attempt.attempt_id.clone(),
                    controller.location(),
                )
                .await;

            if controller.is_stale(generation) {
                return;
            }

            let status = match result {
                Ok(status) => status,
                Err(error) => {
                    controller.inner.polling.lock().unwrap().command = None;
                    controller.dispatch(Action::AuthError {
                        error: format_error(&controller.inner.language, &error, None),
                    });
                    return;
                }
            };

            match status {
                CommandAttemptStatus::Complete { .. } => {
                    controller.finish().await;
                }
                CommandAttemptStatus::Failed { message, .. } => {
                    controller.inner.polling.lock().unwrap().command = None;
                    controller.dispatch(Action::AuthError { error: message });
                }
                CommandAttemptStatus::Expired { .. } => {
                    controller.inner.polling.lock().unwrap().command = None;
                    controller.dispatch(Action::AuthError {
                        error: controller
                            .inner
                            .language
                            .t("provider.connect.command.expired", None),
                    });
                }
                CommandAttemptStatus::Pending { message, .. } => {
                    controller.dispatch(Action::AuthCommand {
                        output: message.unwrap_or_default(),
                    });
                    let delay_ms = controller.inner.poll_interval_ms.unwrap_or(500);
                    controller.schedule_command_poll(attempt, generation, delay_ms);
                }
            }
        })
    }

    fn schedule_command_poll(&self, attempt: CommandAttempt, generation: u64, delay_ms: u64) {
        let Ok(rt) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let mut polling = self.inner.polling.lock().unwrap();
        if polling.disposed || generation != polling.generation {
            return;
        }
        if let Some(prev) = polling.timer.take() {
            prev.abort();
        }
        let controller = self.clone();
        polling.timer = Some(rt.spawn(async move {
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
            controller.poll_command(attempt, generation).await;
        }));
    }

    async fn open(&self) {
        let Some(url) = self.authorization().map(|a| a.url) else {
            return;
        };
        let generation = self.inner.polling.lock().unwrap().generation;

        let opened = match self.inner.host.open_browser(&url) {
            Some(fut) => fut.await.unwrap_or(false),
            None => self.inner.host.open_external(&url).is_ok(),
        };

        if self.is_stale(generation) {
            return;
        }
        self.inner.store.lock().unwrap().browser_failed = !opened;
    }

    async fn select(&self, index: usize, answer: Option<FormAnswer>) {
        let generation = self.cancel_polling();
        self.cancel_attempt();

        let methods = self.methods();
        let Some(selected) = methods.get(index).cloned() else {
            return;
        };
        self.dispatch(Action::MethodSelect { index });

        if let ProviderConnectMethod::Command(cmd) = selected {
            self.dispatch(Action::AuthPending);
            let started = self
                .inner
                .host
                .connect_command(
                    (self.inner.provider)(),
                    cmd.id.as_str().to_owned(),
                    self.location(),
                )
                .await;

            if self.is_stale(generation) {
                if let Ok(attempt) = started {
                    spawn_detached(self.inner.host.cancel_command(
                        (self.inner.provider)(),
                        attempt.attempt_id,
                        self.location(),
                    ));
                }
                return;
            }

            let attempt = match started {
                Ok(attempt) => attempt,
                Err(error) => {
                    self.dispatch(Action::AuthError {
                        error: format_error(&self.inner.language, &error, None),
                    });
                    return;
                }
            };

            self.inner.polling.lock().unwrap().command = Some(attempt.clone());
            self.dispatch(Action::AuthCommand {
                output: String::new(),
            });
            self.schedule_command_poll(attempt, generation, 0);
            return;
        }

        let fields = selected.form();
        let visible = fields.unwrap_or(&[]).iter().any(field_is_visible);

        if visible && answer.is_none() {
            self.dispatch(Action::AuthForm);
            return;
        }

        let mut merged = provider_form_defaults(fields);
        if let Some(ans) = answer {
            merged.extend(ans);
        }
        let merged_opt = if merged.is_empty() {
            None
        } else {
            Some(merged)
        };

        if matches!(selected, ProviderConnectMethod::Key(_)) {
            self.dispatch(Action::AuthAnswer { answer: merged_opt });
            return;
        }

        if fields
            .unwrap_or(&[])
            .iter()
            .any(|field| matches!(field, FormField::Multiselect(_)))
        {
            self.dispatch(Action::AuthError {
                error: self
                    .inner
                    .language
                    .t("provider.connect.error.unsupportedFields", None),
            });
            return;
        }

        self.dispatch(Action::AuthPending);

        if let ProviderConnectMethod::External(external) = selected {
            let saved = self
                .inner
                .host
                .connect_external(
                    (self.inner.provider)(),
                    external.id.as_str().to_owned(),
                    merged_opt,
                    self.location(),
                )
                .await;

            if self.is_stale(generation) {
                return;
            }

            if let Err(error) = saved {
                self.dispatch(Action::AuthError {
                    error: format_error(&self.inner.language, &error, None),
                });
                return;
            }

            self.finish().await;
            return;
        }

        let ProviderConnectMethod::Oauth(oauth) = selected else {
            return;
        };

        let result = match self
            .inner
            .host
            .connect_oauth(
                (self.inner.provider)(),
                oauth.id.as_str().to_owned(),
                merged_opt,
                self.location(),
            )
            .await
        {
            Ok(mut authorization) => {
                if self.is_console() && self.inner.host.platform_kind() == PlatformKind::Desktop {
                    let window_id = self.inner.host.window_id().unwrap_or_default();
                    match rewrite_console_desktop_url(&authorization.url, &window_id) {
                        Ok(rewritten) => {
                            authorization.url = rewritten;
                            Ok(authorization)
                        }
                        Err(err) => Err(err),
                    }
                } else {
                    Ok(authorization)
                }
            }
            Err(err) => Err(err),
        };

        if self.is_stale(generation) {
            if let Ok(authorization) = result {
                spawn_detached(self.inner.host.cancel_oauth(
                    (self.inner.provider)(),
                    authorization.attempt_id,
                    self.location(),
                ));
            }
            return;
        }

        let authorization = match result {
            Ok(auth) => auth,
            Err(error) => {
                let message = if self.is_console() {
                    self.inner
                        .language
                        .t("provider.connect.console.startFailed", None)
                } else {
                    format_error(&self.inner.language, &error, None)
                };
                self.dispatch(Action::AuthError { error: message });
                return;
            }
        };

        self.inner.polling.lock().unwrap().attempt = Some(authorization.clone());
        self.dispatch(Action::AuthWaiting {
            authorization: authorization.clone(),
        });

        // Same as `opencode auth login`: hand the user straight to the browser instead of
        // asking them to click a link and retype a code.
        self.open().await;

        if authorization.mode == AttemptMode::Auto {
            self.schedule_oauth_poll(authorization, generation, 0);
        }
    }

    async fn retry(&self) {
        let (connected, status_failed, authorization, method_index, form_answer) = {
            let store = self.inner.store.lock().unwrap();
            (
                store.connected,
                store.status_failed,
                store.authorization.clone(),
                store.method_index,
                store.form_answer.clone(),
            )
        };

        if connected {
            self.finish().await;
            return;
        }

        if status_failed && let Some(authorization) = authorization {
            let generation = {
                let mut polling = self.inner.polling.lock().unwrap();
                polling.attempt = Some(authorization.clone());
                polling.generation
            };
            {
                let mut store = self.inner.store.lock().unwrap();
                store.state = Some(ProviderAuthState::Waiting);
                store.error = None;
                store.status_failed = false;
            }
            self.poll_oauth(authorization, generation).await;
            return;
        }

        if let Some(index) = method_index {
            self.select(index, form_answer).await;
        }
    }

    fn reset(&self) {
        self.cancel_polling();
        self.cancel_attempt();
        self.dispatch(Action::MethodReset);
    }

    async fn connect_key(&self, key: String) -> Result<(), ServerErrorValue> {
        let integration_id = self
            .inner
            .key_provider
            .as_ref()
            .map(|f| f())
            .unwrap_or_else(|| (self.inner.provider)());
        let answer = self.inner.store.lock().unwrap().form_answer.clone();
        self.inner
            .host
            .connect_key(integration_id, key, answer, self.location())
            .await?;
        self.finish().await;
        Ok(())
    }

    async fn complete_code(&self, code: String) -> Option<String> {
        let Some(authorization) = self.authorization() else {
            return Some(
                self.inner
                    .language
                    .t("provider.connect.oauth.code.invalid", None),
            );
        };

        let result = self
            .inner
            .host
            .complete_oauth(
                (self.inner.provider)(),
                authorization.attempt_id,
                code,
                self.location(),
            )
            .await;

        if let Err(error) = result {
            let fallback = self
                .inner
                .language
                .t("provider.connect.oauth.code.invalid", None);
            return Some(format_error(
                &self.inner.language,
                &error,
                Some(fallback.as_str()),
            ));
        }

        self.finish().await;
        None
    }
}

/// Creates a provider connection controller matching `createProviderConnectionController`.
pub fn create_provider_connection_controller<H: ProviderConnectionHost>(
    options: ProviderConnectionOptions<H>,
) -> ProviderConnectionController<H> {
    ProviderConnectionController {
        inner: Arc::new(ControllerInner {
            provider: options.provider,
            key_provider: options.key_provider,
            directory: options.directory,
            on_complete: options.on_complete,
            auto_select: options.auto_select,
            prepare: options.prepare,
            poll_interval_ms: options.poll_interval_ms,
            language: options.language,
            host: options.host,
            integration: Mutex::new(IntegrationStore {
                loading: true,
                latest: None,
            }),
            store: Mutex::new(ConnectionStore::default()),
            polling: Mutex::new(PollingState::default()),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageProviderProps;
    use crate::schema::form::{
        BooleanField, ExternalField, MultiselectField, NumberField, StringField, When,
    };
    use crate::schema::integration::{AttemptTime, EnvMethod};
    use crate::schema::integration_id::{IntegrationID, IntegrationMethodID};
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::new(LanguageProviderProps::default());
        lang.insert_messages([
            ("provider.connect.method.apiKey", "API key"),
            (
                "provider.connect.console.refreshFailed",
                "Failed to refresh console workspace",
            ),
            (
                "provider.connect.console.statusFailed",
                "Could not check Console sign-in status",
            ),
            (
                "provider.connect.console.expired",
                "Console sign-in expired",
            ),
            ("provider.connect.console.denied", "Console sign-in denied"),
            (
                "provider.connect.console.startFailed",
                "Could not start Console sign-in",
            ),
            ("provider.connect.oauth.expired", "Authorization expired"),
            ("provider.connect.command.expired", "Login command expired"),
            (
                "provider.connect.error.unsupportedFields",
                "Unsupported form fields",
            ),
            ("provider.connect.oauth.code.invalid", "Invalid code"),
        ]);
        lang
    }

    fn attempt_time() -> AttemptTime {
        AttemptTime {
            created: 1.0,
            expires: 100.0,
        }
    }

    struct MockHostState {
        integration: Option<IntegrationInfo>,
        platform: PlatformKind,
        window_id: Option<String>,
        open_browser_result: Option<Result<bool, String>>,
        open_external_ok: bool,
        opened_urls: Vec<String>,
        oauth_connect_result: Option<Result<Attempt, ServerErrorValue>>,
        oauth_statuses: VecDeque<Result<AttemptStatus, ServerErrorValue>>,
        command_connect_result: Option<Result<CommandAttempt, ServerErrorValue>>,
        command_statuses: VecDeque<Result<CommandAttemptStatus, ServerErrorValue>>,
        external_result: Result<(), ServerErrorValue>,
        key_result: Result<(), ServerErrorValue>,
        complete_code_result: Result<(), ServerErrorValue>,
        sync_fails: bool,
        events: Vec<String>,
        cancelled_oauth: Vec<String>,
        cancelled_commands: Vec<String>,
        saved_keys: Vec<(String, String, Option<FormAnswer>)>,
        saved_external: Vec<(String, String, Option<FormAnswer>)>,
    }

    impl Default for MockHostState {
        fn default() -> Self {
            Self {
                integration: None,
                platform: PlatformKind::Desktop,
                window_id: Some("win-42".to_owned()),
                open_browser_result: None,
                open_external_ok: true,
                opened_urls: Vec::new(),
                oauth_connect_result: None,
                oauth_statuses: VecDeque::new(),
                command_connect_result: None,
                command_statuses: VecDeque::new(),
                external_result: Ok(()),
                key_result: Ok(()),
                complete_code_result: Ok(()),
                sync_fails: false,
                events: Vec::new(),
                cancelled_oauth: Vec::new(),
                cancelled_commands: Vec::new(),
                saved_keys: Vec::new(),
                saved_external: Vec::new(),
            }
        }
    }

    struct MockHost {
        state: Mutex<MockHostState>,
    }

    impl MockHost {
        fn new(state: MockHostState) -> Arc<Self> {
            Arc::new(Self {
                state: Mutex::new(state),
            })
        }
    }

    impl ProviderConnectionHost for MockHost {
        fn get_integration(
            &self,
            integration_id: String,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<Option<IntegrationInfo>, ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard.events.push(format!("get:{integration_id}"));
            let info = guard.integration.clone();
            Box::pin(async move { Ok(info) })
        }

        fn connect_command(
            &self,
            integration_id: String,
            method_id: String,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<CommandAttempt, ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .events
                .push(format!("command.connect:{integration_id}:{method_id}"));
            let res = guard.command_connect_result.clone().unwrap_or_else(|| {
                Ok(CommandAttempt {
                    attempt_id: AttemptID("cmd_1".to_owned()),
                    time: attempt_time(),
                })
            });
            Box::pin(async move { res })
        }

        fn command_status(
            &self,
            _integration_id: String,
            attempt_id: AttemptID,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<CommandAttemptStatus, ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .events
                .push(format!("command.status:{}", attempt_id.as_str()));
            let res = guard.command_statuses.pop_front().unwrap_or_else(|| {
                Ok(CommandAttemptStatus::Complete {
                    time: attempt_time(),
                })
            });
            Box::pin(async move { res })
        }

        fn cancel_command(
            &self,
            _integration_id: String,
            attempt_id: AttemptID,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            self.state
                .lock()
                .unwrap()
                .cancelled_commands
                .push(attempt_id.0);
            Box::pin(async { Ok(()) })
        }

        fn connect_external(
            &self,
            integration_id: String,
            method_id: String,
            answer: Option<FormAnswer>,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .saved_external
                .push((integration_id, method_id, answer));
            let res = guard.external_result.clone();
            Box::pin(async move { res })
        }

        fn connect_key(
            &self,
            integration_id: String,
            key: String,
            answer: Option<FormAnswer>,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard.saved_keys.push((integration_id, key, answer));
            let res = guard.key_result.clone();
            Box::pin(async move { res })
        }

        fn connect_oauth(
            &self,
            integration_id: String,
            method_id: String,
            _answer: Option<FormAnswer>,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<Attempt, ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .events
                .push(format!("oauth.connect:{integration_id}:{method_id}"));
            let res = guard.oauth_connect_result.clone().unwrap_or_else(|| {
                Ok(Attempt {
                    attempt_id: AttemptID("att_1".to_owned()),
                    url: "https://auth.example/start".to_owned(),
                    instructions: "Sign in".to_owned(),
                    mode: AttemptMode::Auto,
                    time: attempt_time(),
                })
            });
            Box::pin(async move { res })
        }

        fn oauth_status(
            &self,
            _integration_id: String,
            attempt_id: AttemptID,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<AttemptStatus, ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .events
                .push(format!("oauth.status:{}", attempt_id.as_str()));
            let res = guard.oauth_statuses.pop_front().unwrap_or_else(|| {
                Ok(AttemptStatus::Complete {
                    time: attempt_time(),
                })
            });
            Box::pin(async move { res })
        }

        fn complete_oauth(
            &self,
            _integration_id: String,
            attempt_id: AttemptID,
            code: String,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            let mut guard = self.state.lock().unwrap();
            guard
                .events
                .push(format!("oauth.complete:{}:{code}", attempt_id.as_str()));
            let res = guard.complete_code_result.clone();
            Box::pin(async move { res })
        }

        fn cancel_oauth(
            &self,
            _integration_id: String,
            attempt_id: AttemptID,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            self.state
                .lock()
                .unwrap()
                .cancelled_oauth
                .push(attempt_id.0);
            Box::pin(async { Ok(()) })
        }

        fn invalidate_integration(&self, _location: Option<&LocationRef>) {
            self.state
                .lock()
                .unwrap()
                .events
                .push("invalidate:integration".to_owned());
        }

        fn invalidate_provider(&self, _location: Option<&LocationRef>) {
            self.state
                .lock()
                .unwrap()
                .events
                .push("invalidate:provider".to_owned());
        }

        fn invalidate_model(&self, _location: Option<&LocationRef>) {
            self.state
                .lock()
                .unwrap()
                .events
                .push("invalidate:model".to_owned());
        }

        fn sync_integration(
            &self,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            let fail = self.state.lock().unwrap().sync_fails;
            Box::pin(async move {
                if fail {
                    Err(ServerErrorValue::Text("sync failed".to_owned()))
                } else {
                    Ok(())
                }
            })
        }

        fn sync_provider(
            &self,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            Box::pin(async { Ok(()) })
        }

        fn sync_model(
            &self,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<(), ServerErrorValue>> {
            Box::pin(async { Ok(()) })
        }

        fn platform_kind(&self) -> PlatformKind {
            self.state.lock().unwrap().platform
        }

        fn window_id(&self) -> Option<String> {
            self.state.lock().unwrap().window_id.clone()
        }

        fn open_browser(&self, url: &str) -> Option<BoxFuture<Result<bool, String>>> {
            let mut guard = self.state.lock().unwrap();
            let configured = guard.open_browser_result.clone()?;
            guard.opened_urls.push(url.to_owned());
            Some(Box::pin(async move { configured }))
        }

        fn open_external(&self, url: &str) -> Result<(), String> {
            let mut guard = self.state.lock().unwrap();
            guard.opened_urls.push(url.to_owned());
            if guard.open_external_ok {
                Ok(())
            } else {
                Err("blocked".to_owned())
            }
        }
    }

    #[test]
    fn maps_console_providers_and_computes_hidden_form_defaults() {
        assert_eq!(console_integration("opencode"), "opencode");
        assert_eq!(console_integration("opencode-go"), "opencode");
        assert_eq!(console_integration("anthropic"), "anthropic");

        let fields = vec![
            FormField::String(StringField {
                key: "visible".to_owned(),
                hidden: Some(false),
                default: Some("skip".to_owned()),
                ..Default::default()
            }),
            FormField::String(StringField {
                key: "region".to_owned(),
                hidden: Some(true),
                default: Some("us".to_owned()),
                ..Default::default()
            }),
            FormField::Boolean(BooleanField {
                key: "use_fips".to_owned(),
                hidden: Some(true),
                default: Some(true),
                when: Some(vec![When {
                    key: "region".to_owned(),
                    op: WhenOp::Eq,
                    value: WhenValue::String("us".to_owned()),
                }]),
                ..Default::default()
            }),
            FormField::Number(NumberField {
                key: "inactive".to_owned(),
                hidden: Some(true),
                default: Some(9.0),
                when: Some(vec![When {
                    key: "missing".to_owned(),
                    op: WhenOp::Neq,
                    value: WhenValue::String("x".to_owned()),
                }]),
                ..Default::default()
            }),
            FormField::Multiselect(MultiselectField {
                key: "tags".to_owned(),
                hidden: Some(true),
                default: Some(vec!["a".to_owned(), "b".to_owned()]),
                ..Default::default()
            }),
            FormField::String(StringField {
                key: "after_tag".to_owned(),
                hidden: Some(true),
                default: Some("matched".to_owned()),
                when: Some(vec![When {
                    key: "tags".to_owned(),
                    op: WhenOp::Eq,
                    value: WhenValue::String("b".to_owned()),
                }]),
                ..Default::default()
            }),
            FormField::External(ExternalField {
                key: "ext".to_owned(),
                url: "https://example.com".to_owned(),
                ..Default::default()
            }),
        ];

        let defaults = provider_form_defaults(Some(&fields));
        assert_eq!(defaults.get("visible"), None);
        assert_eq!(
            defaults.get("region"),
            Some(&form::Value::String("us".to_owned()))
        );
        assert_eq!(defaults.get("use_fips"), Some(&form::Value::Bool(true)));
        assert_eq!(defaults.get("inactive"), None);
        assert_eq!(
            defaults.get("after_tag"),
            Some(&form::Value::String("matched".to_owned()))
        );

        let cmd = ProviderConnectMethod::Command(CommandMethod {
            id: IntegrationMethodID::new("cli"),
            label: "CLI".to_owned(),
            command: vec!["login".to_owned()],
        });
        assert!(method_form(Some(&cmd)).is_none());
    }

    #[tokio::test]
    async fn sorts_methods_keys_last_falls_back_to_api_key_and_connects_key() {
        let completed = Arc::new(AtomicUsize::new(0));
        let completed_ref = Arc::clone(&completed);

        let host = MockHost::new(MockHostState {
            integration: Some(IntegrationInfo {
                id: IntegrationID::new("anthropic"),
                name: "Anthropic".to_owned(),
                metadata: None,
                methods: vec![
                    IntegrationMethod::Env(EnvMethod {
                        names: vec!["ANTHROPIC_API_KEY".to_owned()],
                    }),
                    IntegrationMethod::Key(KeyMethod {
                        label: Some("API key".to_owned()),
                        form: Some(vec![FormField::String(StringField {
                            key: "base_url".to_owned(),
                            hidden: Some(true),
                            default: Some("https://api.anthropic.com".to_owned()),
                            ..Default::default()
                        })]),
                    }),
                    IntegrationMethod::Oauth(OAuthMethod {
                        id: IntegrationMethodID::new("oauth"),
                        label: "Sign in".to_owned(),
                        form: None,
                    }),
                ],
                connections: vec![],
            }),
            ..Default::default()
        });

        let controller = create_provider_connection_controller(ProviderConnectionOptions {
            provider: Arc::new(|| "anthropic".to_owned()),
            key_provider: Some(Arc::new(|| "anthropic-key".to_owned())),
            directory: Arc::new(|| Some("/repo".to_owned())),
            on_complete: Arc::new(move || {
                completed_ref.fetch_add(1, Ordering::SeqCst);
            }),
            auto_select: None,
            prepare: None,
            poll_interval_ms: Some(1),
            language: test_language(),
            host: Arc::clone(&host),
        });

        assert!(controller.loading());
        assert!(controller.busy());

        controller.load().await;
        assert!(!controller.loading());
        assert!(!controller.busy());

        let methods = controller.methods();
        assert_eq!(methods.len(), 2);
        assert_eq!(methods[0].method_type(), "oauth");
        assert_eq!(methods[1].method_type(), "key");

        // Select key method (index 1); hidden defaults are captured into form_answer.
        controller.auth().select(1, None).await;
        assert_eq!(controller.method_index(), Some(1));
        assert_eq!(controller.auth().state(), None);

        controller
            .auth()
            .connect_key("sk-test".to_owned())
            .await
            .unwrap();
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Ready));
        assert_eq!(completed.load(Ordering::SeqCst), 1);

        let saved = host.state.lock().unwrap().saved_keys.clone();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].0, "anthropic-key");
        assert_eq!(saved[0].1, "sk-test");
        assert_eq!(
            saved[0].2.as_ref().and_then(|a| a.get("base_url")),
            Some(&form::Value::String("https://api.anthropic.com".to_owned()))
        );
        let events = host.state.lock().unwrap().events.clone();
        assert!(events.contains(&"invalidate:integration".to_owned()));
        assert!(events.contains(&"invalidate:provider".to_owned()));
        assert!(events.contains(&"invalidate:model".to_owned()));
    }

    #[tokio::test(start_paused = true)]
    async fn console_desktop_oauth_rewrites_url_handles_status_retry_and_prepare() {
        let completed = Arc::new(AtomicUsize::new(0));
        let completed_ref = Arc::clone(&completed);
        let allow_prepare = Arc::new(AtomicBool::new(false));
        let allow_prepare_ref = Arc::clone(&allow_prepare);

        let host = MockHost::new(MockHostState {
            integration: Some(IntegrationInfo {
                id: IntegrationID::new("opencode"),
                name: "OpenCode".to_owned(),
                metadata: None,
                methods: vec![IntegrationMethod::Oauth(OAuthMethod {
                    id: IntegrationMethodID::new("console"),
                    label: "Sign in".to_owned(),
                    form: None,
                })],
                connections: vec![],
            }),
            platform: PlatformKind::Desktop,
            window_id: Some("win-99".to_owned()),
            open_browser_result: Some(Ok(false)),
            oauth_connect_result: Some(Ok(Attempt {
                attempt_id: AttemptID("att_console".to_owned()),
                url: "https://console.opencode.ai/auth?foo=1".to_owned(),
                instructions: "Sign in".to_owned(),
                mode: AttemptMode::Auto,
                time: attempt_time(),
            })),
            oauth_statuses: VecDeque::from([
                Err(ServerErrorValue::Text("network glitch".to_owned())),
                Ok(AttemptStatus::Complete {
                    time: attempt_time(),
                }),
            ]),
            ..Default::default()
        });

        let controller = create_provider_connection_controller(ProviderConnectionOptions {
            provider: Arc::new(|| CONSOLE_INTEGRATION.to_owned()),
            key_provider: None,
            directory: Arc::new(|| Some("/repo".to_owned())),
            on_complete: Arc::new(move || {
                completed_ref.fetch_add(1, Ordering::SeqCst);
            }),
            auto_select: None,
            prepare: Some(Arc::new(move |_| {
                let ok = allow_prepare_ref.load(Ordering::SeqCst);
                Box::pin(async move { ok })
            })),
            poll_interval_ms: Some(1),
            language: test_language(),
            host: Arc::clone(&host),
        });

        // Load without auto-select: single method makes busy() true before auto-select fires.
        controller.load_integration().await;
        assert!(controller.busy());

        controller.apply_auto_select().await;
        // Wait briefly for the spawned poll_oauth(delay=0) to hit the first status error.
        tokio::time::sleep(Duration::from_millis(25)).await;

        assert!(controller.browser_failed());
        let opened = host.state.lock().unwrap().opened_urls.clone();
        assert_eq!(opened.len(), 1);
        assert!(opened[0].contains("client_id=opencode-desktop"));
        assert!(opened[0].contains("return_window=win-99"));
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Error));
        assert_eq!(
            controller.auth().error().as_deref(),
            Some("Could not check Console sign-in status")
        );

        // Retry resumes polling the open attempt; status returns Complete, then prepare() returns false -> refreshFailed.
        controller.auth().retry().await;
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Error));
        assert_eq!(
            controller.auth().error().as_deref(),
            Some("Failed to refresh console workspace")
        );
        assert_eq!(completed.load(Ordering::SeqCst), 0);

        // Retry after connected=true only re-runs finish()/prepare() without re-starting OAuth.
        allow_prepare.store(true, Ordering::SeqCst);
        controller.auth().retry().await;
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Ready));
        assert_eq!(completed.load(Ordering::SeqCst), 1);
    }

    #[tokio::test(start_paused = true)]
    async fn handles_command_streaming_code_completion_external_and_dispose_cancellation() {
        let completed = Arc::new(AtomicUsize::new(0));
        let completed_ref = Arc::clone(&completed);

        let host = MockHost::new(MockHostState {
            integration: Some(IntegrationInfo {
                id: IntegrationID::new("custom"),
                name: "Custom".to_owned(),
                metadata: None,
                methods: vec![
                    IntegrationMethod::Command(CommandMethod {
                        id: IntegrationMethodID::new("cli"),
                        label: "CLI login".to_owned(),
                        command: vec!["custom".to_owned(), "login".to_owned()],
                    }),
                    IntegrationMethod::Oauth(OAuthMethod {
                        id: IntegrationMethodID::new("code_oauth"),
                        label: "Code OAuth".to_owned(),
                        form: None,
                    }),
                    IntegrationMethod::External(ExternalMethod {
                        id: IntegrationMethodID::new("ext"),
                        label: "External".to_owned(),
                        form: Some(vec![FormField::String(StringField {
                            key: "profile".to_owned(),
                            hidden: Some(false),
                            ..Default::default()
                        })]),
                    }),
                    IntegrationMethod::Oauth(OAuthMethod {
                        id: IntegrationMethodID::new("multi"),
                        label: "Unsupported".to_owned(),
                        form: Some(vec![FormField::Multiselect(MultiselectField {
                            key: "scopes".to_owned(),
                            hidden: Some(true),
                            options: vec![],
                            ..Default::default()
                        })]),
                    }),
                ],
                connections: vec![],
            }),
            command_statuses: VecDeque::from([
                Ok(CommandAttemptStatus::Pending {
                    message: Some("Step 1...".to_owned()),
                    time: attempt_time(),
                }),
                Ok(CommandAttemptStatus::Complete {
                    time: attempt_time(),
                }),
            ]),
            oauth_connect_result: Some(Ok(Attempt {
                attempt_id: AttemptID("att_code".to_owned()),
                url: "https://auth.example/code".to_owned(),
                instructions: "Enter code".to_owned(),
                mode: AttemptMode::Code,
                time: attempt_time(),
            })),
            ..Default::default()
        });

        let controller = create_provider_connection_controller(ProviderConnectionOptions {
            provider: Arc::new(|| "custom".to_owned()),
            key_provider: None,
            directory: Arc::new(|| None),
            on_complete: Arc::new(move || {
                completed_ref.fetch_add(1, Ordering::SeqCst);
            }),
            auto_select: None,
            prepare: None,
            poll_interval_ms: Some(5),
            language: test_language(),
            host: Arc::clone(&host),
        });

        controller.load().await;

        // 1. Command streaming completes after pending output.
        controller.auth().select(0, None).await;
        tokio::time::sleep(Duration::from_millis(40)).await;
        assert_eq!(controller.output().as_deref(), Some("Step 1..."));
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Ready));
        assert_eq!(completed.load(Ordering::SeqCst), 1);

        // 2. External method with visible field enters Form state until answer is supplied.
        controller.auth().select(2, None).await;
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Form));
        let mut ans = FormAnswer::new();
        ans.insert(
            "profile".to_owned(),
            form::Value::String("default".to_owned()),
        );
        controller.auth().select(2, Some(ans)).await;
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Ready));
        assert_eq!(completed.load(Ordering::SeqCst), 2);
        assert_eq!(host.state.lock().unwrap().saved_external.len(), 1);

        // 3. Multiselect field reports unsupportedFields error.
        controller.auth().select(3, None).await;
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Error));
        assert_eq!(
            controller.auth().error().as_deref(),
            Some("Unsupported form fields")
        );

        // 4. Resetting a pending command cancels it on the server.
        host.state.lock().unwrap().command_statuses =
            VecDeque::from([Ok(CommandAttemptStatus::Pending {
                message: Some("Waiting...".to_owned()),
                time: attempt_time(),
            })]);
        controller.auth().select(0, None).await;
        controller.auth().reset();
        tokio::time::sleep(Duration::from_millis(15)).await;
        assert_eq!(
            host.state.lock().unwrap().cancelled_commands,
            vec!["cmd_1".to_owned()]
        );

        // 5. Code-mode OAuth: invalid code returns error string; dispose cancels open attempt.
        controller.auth().select(1, None).await;
        assert_eq!(controller.auth().state(), Some(ProviderAuthState::Waiting));

        host.state.lock().unwrap().complete_code_result =
            Err(ServerErrorValue::Text(String::new()));
        let err = controller.auth().complete_code("bad".to_owned()).await;
        assert_eq!(err.as_deref(), Some("Invalid code"));

        // Dispose cancels the open OAuth attempt on server.
        controller.dispose();
        tokio::time::sleep(Duration::from_millis(15)).await;
        assert_eq!(
            host.state.lock().unwrap().cancelled_oauth,
            vec!["att_code".to_owned()]
        );
    }
}
