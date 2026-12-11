//! 1:1 port of `packages/app/src/settings/providers/controller.ts`.

use crate::providers::catalog::console::{
    ConsoleProvider, ConsoleProviderGroup, console_provider_group,
};
use crate::providers::connect::controller::{CONSOLE_INTEGRATION, CONSOLE_PROVIDERS};
use crate::runtime::react::language::SharedLanguage;
use crate::runtime::react::source::SharedSource;
use crate::runtime::server::types::{
    Model, Provider, ProviderSource as RuntimeProviderSource,
};
use crate::schema::connection::{self, CredentialMethod};
use crate::schema::integration;
use crate::schema::provider_removal;
use crate::settings::providers::accounts::{
    ConnectionInfo as AccountConnectionInfo, IntegrationInfo as AccountsIntegrationInfo,
    ProviderAccount, active_provider_account, provider_accounts,
};
use crate::settings::state::{SettingsState, settings_state};
use crate::shell::notifications::toast::{AppToastOptions, ToastVariant};
use crate::ui::context::i18n::{UiI18nParamValue, UiI18nParams};
use crate::util::integration_order::{
    Integration as OrderIntegration, IntegrationConnectionRef as OrderConnectionRef,
    compare as compare_integrations, provider_rank,
};
use crate::workspaces::location::LocationRef;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Effective source classification for a connected provider (`ProviderSource`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderSource {
    Env,
    Api,
    Account,
    Config,
    Custom,
}

/// Disconnect lifecycle state tracked per provider id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderDisconnectingStatus {
    Removing,
    Removed,
    Absent,
}

/// Provider row item exposed in provider settings (`ProviderItem` from `providers.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProviderItem {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical: Option<String>,
    #[serde(rename = "integrationID", skip_serializing_if = "Option::is_none")]
    pub integration_id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<RuntimeProviderSource>,
    #[serde(default)]
    pub models: BTreeMap<String, Model>,
    pub paid: bool,
}

impl ProviderItem {
    pub fn from_provider(provider: Provider) -> Self {
        let paid = provider.models.values().any(|model| model.cost.input > 0.0);
        Self {
            id: provider.id,
            canonical: provider.canonical,
            integration_id: provider.integration_id,
            name: provider.name,
            source: Some(provider.source),
            models: provider.models,
            paid,
        }
    }

    fn as_console_provider(&self) -> ConsoleProvider {
        ConsoleProvider {
            id: self.id.clone(),
            integration_id: self.integration_id.clone(),
            name: self.name.clone(),
        }
    }
}

/// Server API surface consumed by [`ProviderSettingsController`].
pub trait ProviderSettingsApi: Send + Sync {
    fn get_integration(
        &self,
        integration_id: String,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<Option<integration::Info>, String>>;

    fn activate_credential(&self, credential_id: String) -> BoxFuture<Result<(), String>>;

    fn remove_credential(&self, credential_id: String) -> BoxFuture<Result<(), String>>;

    fn remove_provider(
        &self,
        provider_id: String,
        dry_run: bool,
        location: Option<LocationRef>,
    ) -> BoxFuture<Result<provider_removal::Result, String>>;
}

/// Snapshot owned by [`ProviderSettingsServices::snapshot`].
#[derive(Clone)]
pub struct ProviderSettingsSnapshot {
    pub language: SharedLanguage,
    pub directory: Option<String>,
    pub api: Arc<dyn ProviderSettingsApi>,
    pub providers: Vec<ProviderItem>,
    pub integrations: Vec<integration::Info>,
    pub roles: HashMap<String, String>,
    pub selected: Option<String>,
}

pub type ProviderConnectedCallback = Arc<dyn Fn(String) + Send + Sync>;
pub type ProviderClosedCallback = Arc<dyn Fn() + Send + Sync>;
pub type ProviderConnectFn = Arc<
    dyn Fn(Option<String>, ProviderConnectedCallback, ProviderClosedCallback) + Send + Sync,
>;
pub type ProviderAddCallback = Arc<dyn Fn() + Send + Sync>;
pub type ProviderManageFn = Arc<dyn Fn(String, String, ProviderAddCallback) + Send + Sync>;
pub type ProviderRefreshFn = Arc<dyn Fn() -> BoxFuture<Result<(), String>> + Send + Sync>;
pub type ProviderNotifyFn = Arc<dyn Fn(AppToastOptions) + Send + Sync>;
pub type ProviderSelectFn = Arc<dyn Fn(String) + Send + Sync>;
pub type ProviderOpenVoiceFn = Arc<dyn Fn() + Send + Sync>;

/// Service bundle consumed by [`create_provider_settings_controller`] (`ProviderSettingsServices`).
#[derive(Clone)]
pub struct ProviderSettingsServices {
    pub snapshot: Arc<dyn SharedSource<ProviderSettingsSnapshot>>,
    pub connect: ProviderConnectFn,
    pub manage: ProviderManageFn,
    pub refresh: ProviderRefreshFn,
    pub notify: ProviderNotifyFn,
    pub select: ProviderSelectFn,
    pub open_voice: Option<ProviderOpenVoiceFn>,
}

/// Pending provider removal confirmation payload (`state.removal`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProviderRemovalConfirmation {
    pub item: ProviderItem,
    pub name: String,
    pub preview: provider_removal::Result,
}

/// Reactive state owned by [`ProviderSettingsController`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderSettingsState {
    pub disconnecting: BTreeMap<String, ProviderDisconnectingStatus>,
    pub console_expanded: bool,
    pub connecting: bool,
    pub credential_id: Option<String>,
    pub removal: Option<ProviderRemovalConfirmation>,
}

fn i18n_param(key: &str, value: &str) -> UiI18nParams {
    let mut params = UiI18nParams::new();
    params.insert(key.to_owned(), UiI18nParamValue::String(value.to_owned()));
    params
}

fn to_accounts_integration(info: &integration::Info) -> AccountsIntegrationInfo {
    AccountsIntegrationInfo {
        id: info.id.as_str().to_owned(),
        name: info.name.clone(),
        methods: Vec::new(),
        connections: info
            .connections
            .iter()
            .map(|conn| match conn {
                connection::Info::Credential(cred) => {
                    AccountConnectionInfo::Credential(ProviderAccount {
                        id: cred.id.as_str().to_owned(),
                        label: cred.label.clone(),
                        method: match cred.method {
                            CredentialMethod::Key => "key".to_owned(),
                            CredentialMethod::Oauth => "oauth".to_owned(),
                            CredentialMethod::External => "external".to_owned(),
                        },
                    })
                }
                connection::Info::Env(env) => AccountConnectionInfo::Env {
                    name: env.name.clone(),
                },
            })
            .collect(),
    }
}

fn to_order_integration(info: &integration::Info) -> OrderIntegration {
    OrderIntegration {
        id: info.id.as_str().to_owned(),
        name: info.name.clone(),
        metadata: info.metadata.clone(),
        connections: info
            .connections
            .iter()
            .map(|conn| match conn {
                connection::Info::Credential(cred) => OrderConnectionRef::Credential {
                    id: cred.id.as_str().to_owned(),
                },
                connection::Info::Env(env) => OrderConnectionRef::Env {
                    name: env.name.clone(),
                },
            })
            .collect(),
    }
}

/// Resolves the provider note translation key matching `PROVIDER_NOTES` in `controller.ts`.
pub fn provider_note_key(id: &str) -> Option<&'static str> {
    if id == "red-router" {
        return Some("dialog.provider.redRouter.note");
    }
    if id == "opencode" {
        return Some("dialog.provider.opencode.note");
    }
    if id == "opencode-go" {
        return Some("dialog.provider.opencodeGo.tagline");
    }
    if id == "anthropic" {
        return Some("dialog.provider.anthropic.note");
    }
    if id.starts_with("github-copilot") {
        return Some("dialog.provider.copilot.note");
    }
    if id == "openai" {
        return Some("dialog.provider.openai.note");
    }
    if id == "google" {
        return Some("dialog.provider.google.note");
    }
    if id == "openrouter" {
        return Some("dialog.provider.openrouter.note");
    }
    if id == "vercel" {
        return Some("dialog.provider.vercel.note");
    }
    if id == "openai-compatible" {
        return Some("dialog.provider.custom.description");
    }
    None
}

/// Headless provider settings controller returned by [`create_provider_settings_controller`].
#[derive(Clone)]
pub struct ProviderSettingsController {
    services: ProviderSettingsServices,
    state: SettingsState<ProviderSettingsState>,
}

impl ProviderSettingsController {
    pub fn source(&self) -> &SettingsState<ProviderSettingsState> {
        &self.state
    }

    pub fn update(&self, patch: impl FnOnce(&mut ProviderSettingsState)) {
        self.state.update(patch);
    }

    fn language(&self) -> SharedLanguage {
        self.services.snapshot.get_snapshot().language
    }

    fn update_disconnecting(&self, ids: &[String], status: Option<ProviderDisconnectingStatus>) {
        self.state.update(|draft| {
            for id in ids {
                match status {
                    Some(value) => {
                        draft.disconnecting.insert(id.clone(), value);
                    }
                    None => {
                        draft.disconnecting.remove(id);
                    }
                }
            }
        });
    }

    pub fn connect(&self, provider: Option<String>) {
        self.state.update(|draft| {
            draft.connecting = true;
        });

        let controller_for_connected = self.clone();
        let on_connected: ProviderConnectedCallback = Arc::new(move |id| {
            if CONSOLE_PROVIDERS.contains(&id.as_str()) {
                controller_for_connected.state.update(|draft| {
                    draft.disconnecting.clear();
                });
                return;
            }
            controller_for_connected.update_disconnecting(&[id], None);
        });

        let state_for_closed = self.state.clone();
        let on_closed: ProviderClosedCallback = Arc::new(move || {
            state_for_closed.update(|draft| {
                draft.connecting = false;
            });
        });

        (self.services.connect)(provider, on_connected, on_closed);
    }

    pub fn manage(&self, item: &ProviderItem, name: &str) {
        let id = item
            .integration_id
            .clone()
            .unwrap_or_else(|| item.id.clone());
        let controller = self.clone();
        let id_for_add = id.clone();
        (self.services.manage)(
            id,
            name.to_owned(),
            Arc::new(move || controller.connect(Some(id_for_add.clone()))),
        );
    }

    pub fn integration(&self, item: &ProviderItem) -> Option<integration::Info> {
        let id = item.integration_id.as_deref().unwrap_or(&item.id);
        self.services
            .snapshot
            .get_snapshot()
            .integrations
            .into_iter()
            .find(|entry| entry.id.as_str() == id)
    }

    pub fn available(&self) -> Vec<ProviderItem> {
        let snapshot = self.services.snapshot.get_snapshot();
        let console_items: Vec<ConsoleProvider> = snapshot
            .providers
            .iter()
            .map(ProviderItem::as_console_provider)
            .collect();
        let managed_console = console_provider_group(&console_items);

        let console_connected = snapshot
            .integrations
            .iter()
            .find(|item| item.id.as_str() == CONSOLE_INTEGRATION)
            .is_some_and(|item| {
                item.connections.iter().any(|connection| {
                    matches!(
                        connection,
                        connection::Info::Credential(_) | connection::Info::Env(_)
                    )
                })
            });

        // Hides the free `opencode` row while a new Console grant is still loading its workspace providers.
        let console_transition = self.state.get_snapshot().connecting
            && snapshot
                .selected
                .as_deref()
                .is_some_and(|selected| CONSOLE_PROVIDERS.contains(&selected))
            && console_connected
            && managed_console.is_none();

        let mut filtered: Vec<ProviderItem> = snapshot
            .providers
            .into_iter()
            .filter(|provider| {
                provider.id != "opencode"
                    || (!console_transition
                        && (managed_console.is_some() || console_connected || provider.paid))
            })
            .collect();
        filtered.sort_by_key(|provider| u8::from(provider.id != "opencode-go"));
        filtered
    }

    pub fn connected(&self) -> Vec<ProviderItem> {
        let disconnecting = self.state.get_snapshot().disconnecting;
        self.available()
            .into_iter()
            .filter(|item| !disconnecting.contains_key(&item.id))
            .collect()
    }

    pub fn console_group(&self) -> Option<ConsoleProviderGroup> {
        let available: Vec<ConsoleProvider> = self
            .available()
            .iter()
            .map(ProviderItem::as_console_provider)
            .collect();
        console_provider_group(&available)
    }

    pub fn displayed(&self) -> Vec<ProviderItem> {
        let Some(group) = self.console_group() else {
            return self.connected();
        };
        let grouped: HashSet<String> = group
            .providers
            .into_iter()
            .filter(|item| item.id != group.root.id)
            .map(|item| item.id)
            .collect();
        self.connected()
            .into_iter()
            .filter(|item| !grouped.contains(&item.id))
            .collect()
    }

    /// The popular providers of the connect list, in its order (RedRouter and 9router first).
    pub fn popular(&self) -> Vec<integration::Info> {
        let connected_ids: HashSet<String> = self
            .connected()
            .into_iter()
            .map(|provider| provider.id)
            .collect();
        let mut items: Vec<integration::Info> = self
            .services
            .snapshot
            .get_snapshot()
            .integrations
            .into_iter()
            .filter(|entry| provider_rank(entry.id.as_str()) < 99)
            .filter(|entry| {
                // The Console account (integration `opencode`) shares its id with the Zen provider.
                // A stored API key makes Zen "connected" without any account, so the Popular list
                // keeps the sign-in row until the active credential is an OAuth grant.
                if entry.id.as_str() == CONSOLE_INTEGRATION {
                    let first_credential = entry.connections.iter().find_map(|conn| match conn {
                        connection::Info::Credential(cred) => Some(cred),
                        connection::Info::Env(_) => None,
                    });
                    return first_credential.map(|cred| cred.method)
                        != Some(CredentialMethod::Oauth);
                }

                !connected_ids.contains(entry.id.as_str()) && entry.connections.is_empty()
            })
            .collect();

        items.sort_by(|a, b| {
            compare_integrations(&to_order_integration(a), &to_order_integration(b))
        });
        items
    }

    pub fn reconcile(&self) {
        let ids: HashSet<String> = self
            .available()
            .into_iter()
            .map(|item| item.id)
            .collect();
        let current = self.state.get_snapshot().disconnecting;
        for (id, status) in current {
            if matches!(
                status,
                ProviderDisconnectingStatus::Removing | ProviderDisconnectingStatus::Removed
            ) && !ids.contains(&id)
            {
                self.update_disconnecting(&[id], Some(ProviderDisconnectingStatus::Absent));
                continue;
            }

            if status == ProviderDisconnectingStatus::Absent && ids.contains(&id) {
                self.update_disconnecting(&[id], None);
            }
        }
    }

    // Connection state comes from the integration list like the TUI: credential
    // connections mean an API key or OAuth grant, env connections mean detected
    // environment variables, and a connectionless integration is config-provided.
    pub fn provider_source(&self, item: &ProviderItem) -> Option<ProviderSource> {
        if let Some(current) = self.integration(item) {
            if let Some(cred) = current.connections.iter().find_map(|conn| match conn {
                connection::Info::Credential(cred) => Some(cred),
                connection::Info::Env(_) => None,
            }) {
                return Some(if cred.method == CredentialMethod::Oauth {
                    ProviderSource::Account
                } else {
                    ProviderSource::Api
                });
            }

            if current
                .connections
                .iter()
                .any(|conn| matches!(conn, connection::Info::Env(_)))
            {
                return Some(ProviderSource::Env);
            }

            return Some(ProviderSource::Config);
        }

        item.source.map(|value| match value {
            RuntimeProviderSource::Env => ProviderSource::Env,
            RuntimeProviderSource::Api => ProviderSource::Api,
            RuntimeProviderSource::Config => ProviderSource::Config,
            RuntimeProviderSource::Custom => ProviderSource::Custom,
        })
    }

    /// Returns the localized source tag for a provider (`type` in `controller.ts`).
    pub fn provider_type(&self, item: &ProviderItem) -> String {
        let language = self.language();
        match self.provider_source(item) {
            Some(ProviderSource::Env) => language.t("settings.providers.tag.environment", None),
            Some(ProviderSource::Api) => language.t("provider.connect.method.apiKey", None),
            Some(ProviderSource::Account) => language.t("settings.providers.tag.account", None),
            Some(ProviderSource::Config) => language.t("settings.providers.tag.config", None),
            Some(ProviderSource::Custom) => language.t("settings.providers.tag.custom", None),
            None => language.t("settings.providers.tag.other", None),
        }
    }

    pub fn can_disconnect(&self, item: &ProviderItem) -> bool {
        if let Some(current) = self.integration(item) {
            return current
                .connections
                .iter()
                .any(|conn| matches!(conn, connection::Info::Credential(_)));
        }
        !matches!(
            self.provider_source(item),
            Some(ProviderSource::Env | ProviderSource::Config)
        )
    }

    /// A RedRouter connection says what its key may do: an admin key also manages keys over MCP.
    pub fn key_role(&self, item: &ProviderItem) -> Option<String> {
        let snapshot = self.services.snapshot.get_snapshot();
        match snapshot.roles.get(&item.id).map(String::as_str) {
            Some("admin") => Some(snapshot.language.t("settings.providers.tag.adminKey", None)),
            Some("standard") => {
                Some(snapshot.language.t("settings.providers.tag.standardKey", None))
            }
            _ => None,
        }
    }

    pub fn can_manage_accounts(&self, item: &ProviderItem) -> bool {
        let info = self.integration(item).map(|entry| to_accounts_integration(&entry));
        !provider_accounts(info.as_ref()).is_empty()
    }

    pub fn note(&self, id: &str) -> Option<&'static str> {
        provider_note_key(id)
    }

    pub async fn disconnect(&self, item: &ProviderItem, name: &str) {
        if self.state.get_snapshot().disconnecting.contains_key(&item.id) {
            return;
        }
        let ids = match self.console_group() {
            Some(group) if group.root.id == item.id => {
                group.providers.into_iter().map(|p| p.id).collect()
            }
            _ => vec![item.id.clone()],
        };
        self.update_disconnecting(&ids, Some(ProviderDisconnectingStatus::Removing));

        let snapshot = self.services.snapshot.get_snapshot();
        let location = snapshot
            .directory
            .filter(|dir| !dir.is_empty())
            .map(|directory| LocationRef {
                directory,
                workspace_id: None,
            });
        let integration_id = item
            .integration_id
            .clone()
            .unwrap_or_else(|| item.id.clone());

        let result = snapshot.api.get_integration(integration_id, location).await;
        let integration_data = match result {
            Ok(data) => data,
            Err(message) => {
                self.update_disconnecting(&ids, None);
                let language = self.language();
                let params = i18n_param("provider", name);
                (self.services.notify)(AppToastOptions {
                    title: Some(language.t("common.requestFailed", None)),
                    description: Some(language.t_dynamic(
                        "provider.disconnect.toast.failed.description",
                        &message,
                        Some(&params),
                    )),
                    ..AppToastOptions::default()
                });
                return;
            }
        };

        let credential_ids: Vec<String> = integration_data
            .map(|entry| {
                entry
                    .connections
                    .into_iter()
                    .filter_map(|conn| match conn {
                        connection::Info::Credential(cred) => Some(cred.id.as_str().to_owned()),
                        connection::Info::Env(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default();

        if credential_ids.is_empty() {
            let language = self.language();
            let params = i18n_param("provider", name);
            (self.services.notify)(AppToastOptions {
                title: Some(language.t("common.requestFailed", None)),
                description: Some(language.t(
                    "provider.disconnect.toast.noCredentials.description",
                    Some(&params),
                )),
                ..AppToastOptions::default()
            });
            return;
        }

        let api = self.services.snapshot.get_snapshot().api;
        let mut set = tokio::task::JoinSet::new();
        for credential_id in credential_ids {
            let api_clone = Arc::clone(&api);
            set.spawn(async move { api_clone.remove_credential(credential_id).await });
        }

        let mut remove_error: Option<String> = None;
        while let Some(joined) = set.join_next().await {
            match joined {
                Ok(Ok(())) => {}
                Ok(Err(err)) => {
                    if remove_error.is_none() {
                        remove_error = Some(err);
                    }
                }
                Err(join_err) => {
                    if remove_error.is_none() {
                        remove_error = Some(join_err.to_string());
                    }
                }
            }
        }

        if let Some(message) = remove_error {
            self.update_disconnecting(&ids, None);
            let language = self.language();
            let params = i18n_param("provider", name);
            (self.services.notify)(AppToastOptions {
                title: Some(language.t("common.requestFailed", None)),
                description: Some(language.t_dynamic(
                    "provider.disconnect.toast.failed.description",
                    &message,
                    Some(&params),
                )),
                ..AppToastOptions::default()
            });
            return;
        }

        self.update_disconnecting(&ids, Some(ProviderDisconnectingStatus::Removed));
        let language = self.language();
        let params = i18n_param("provider", name);
        (self.services.notify)(AppToastOptions {
            variant: Some(ToastVariant::Success),
            icon: Some("circle-check".to_owned()),
            title: Some(language.t("provider.disconnect.toast.disconnected.title", Some(&params))),
            description: Some(
                language.t("provider.disconnect.toast.disconnected.description", Some(&params)),
            ),
            ..AppToastOptions::default()
        });
    }

    fn account_error(&self, message: String) {
        let language = self.language();
        (self.services.notify)(AppToastOptions {
            title: Some(language.t("common.requestFailed", None)),
            description: Some(message),
            ..AppToastOptions::default()
        });
    }

    pub async fn activate(
        &self,
        provider: &ProviderItem,
        provider_name: &str,
        account: &ProviderAccount,
    ) {
        let current = self
            .integration(provider)
            .map(|entry| to_accounts_integration(&entry));
        if active_provider_account(current.as_ref())
            .as_ref()
            .is_some_and(|active| active.id == account.id)
        {
            return;
        }

        self.state.update(|draft| {
            draft.credential_id = Some(account.id.clone());
        });

        let api = self.services.snapshot.get_snapshot().api;
        let step = match api.activate_credential(account.id.clone()).await {
            Ok(()) => (self.services.refresh)().await,
            Err(err) => Err(err),
        };

        match step {
            Ok(()) => {
                let language = self.language();
                let title_params = i18n_param("provider", provider_name);
                let desc_params = i18n_param("account", &account.label);
                (self.services.notify)(AppToastOptions {
                    variant: Some(ToastVariant::Success),
                    icon: Some("circle-check".to_owned()),
                    title: Some(
                        language.t("settings.providers.account.switched.title", Some(&title_params)),
                    ),
                    description: Some(language.t(
                        "settings.providers.account.switched.description",
                        Some(&desc_params),
                    )),
                    ..AppToastOptions::default()
                });
            }
            Err(err) => self.account_error(err),
        }

        self.state.update(|draft| {
            draft.credential_id = None;
        });
    }

    pub async fn remove(
        &self,
        provider: &ProviderItem,
        provider_name: &str,
        account: &ProviderAccount,
    ) {
        let current = self
            .integration(provider)
            .map(|entry| to_accounts_integration(&entry));
        let is_final = provider_accounts(current.as_ref()).len() == 1;

        self.state.update(|draft| {
            draft.credential_id = Some(account.id.clone());
        });

        let api = self.services.snapshot.get_snapshot().api;
        let step = match api.remove_credential(account.id.clone()).await {
            Ok(()) => (self.services.refresh)().await,
            Err(err) => Err(err),
        };

        match step {
            Ok(()) => {
                let language = self.language();
                let title = if is_final {
                    let params = i18n_param("provider", provider_name);
                    language.t("provider.disconnect.toast.disconnected.title", Some(&params))
                } else {
                    let params = i18n_param("account", &account.label);
                    language.t("settings.providers.account.removed.title", Some(&params))
                };
                let desc_params = i18n_param("provider", provider_name);
                let description = language.t(
                    if is_final {
                        "provider.disconnect.toast.disconnected.description"
                    } else {
                        "settings.providers.account.removed.description"
                    },
                    Some(&desc_params),
                );
                (self.services.notify)(AppToastOptions {
                    variant: Some(ToastVariant::Success),
                    icon: Some("circle-check".to_owned()),
                    title: Some(title),
                    description: Some(description),
                    ..AppToastOptions::default()
                });
            }
            Err(err) => self.account_error(err),
        }

        self.state.update(|draft| {
            draft.credential_id = None;
        });
    }

    pub async fn remove_provider(&self, item: &ProviderItem, name: &str) {
        let snapshot = self.services.snapshot.get_snapshot();
        let location = snapshot
            .directory
            .filter(|dir| !dir.is_empty())
            .map(|directory| LocationRef {
                directory,
                workspace_id: None,
            });
        let provider_id = item
            .integration_id
            .clone()
            .unwrap_or_else(|| item.id.clone());

        match snapshot.api.remove_provider(provider_id, true, location).await {
            Ok(preview) => {
                if provider_removal::empty(&preview) {
                    let language = self.language();
                    let params = i18n_param("provider", name);
                    (self.services.notify)(AppToastOptions {
                        title: Some(
                            language.t("settings.providers.remove.empty", Some(&params)),
                        ),
                        ..AppToastOptions::default()
                    });
                    return;
                }
                self.state.update(|draft| {
                    draft.removal = Some(ProviderRemovalConfirmation {
                        item: item.clone(),
                        name: name.to_owned(),
                        preview,
                    });
                });
            }
            Err(err) => self.account_error(err),
        }
    }

    pub async fn confirm_removal(&self) -> bool {
        let Some(removal) = self.state.get_snapshot().removal else {
            return false;
        };
        let snapshot = self.services.snapshot.get_snapshot();
        let location = snapshot
            .directory
            .filter(|dir| !dir.is_empty())
            .map(|directory| LocationRef {
                directory,
                workspace_id: None,
            });
        let provider_id = removal
            .item
            .integration_id
            .clone()
            .unwrap_or_else(|| removal.item.id.clone());

        let step = match snapshot.api.remove_provider(provider_id, false, location).await {
            Ok(_) => (self.services.refresh)().await,
            Err(err) => Err(err),
        };

        match step {
            Ok(()) => {
                let language = self.language();
                let params = i18n_param("provider", &removal.name);
                (self.services.notify)(AppToastOptions {
                    variant: Some(ToastVariant::Success),
                    icon: Some("circle-check".to_owned()),
                    title: Some(
                        language.t("settings.providers.remove.removed.title", Some(&params)),
                    ),
                    description: Some(
                        language.t("settings.providers.remove.removed.description", None),
                    ),
                    ..AppToastOptions::default()
                });
                self.state.update(|draft| {
                    draft.removal = None;
                });
                true
            }
            Err(err) => {
                self.account_error(err);
                false
            }
        }
    }
}

pub fn create_provider_settings_controller(
    services: ProviderSettingsServices,
) -> ProviderSettingsController {
    ProviderSettingsController {
        services,
        state: settings_state(ProviderSettingsState::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::react::language::shared_language;
    use crate::runtime::react::source::shared_source;
    use crate::schema::connection::{CredentialInfo, EnvInfo};
    use crate::schema::credential;
    use crate::schema::integration_id::IntegrationID;
    use std::sync::Mutex;

    #[derive(Default)]
    struct StubApi {
        integrations: Mutex<HashMap<String, integration::Info>>,
        activated: Mutex<Vec<String>>,
        removed_credentials: Mutex<Vec<String>>,
        fail_remove_credential: Mutex<Option<String>>,
        remove_preview: Mutex<Option<provider_removal::Result>>,
        remove_calls: Mutex<Vec<(String, bool)>>,
    }

    impl ProviderSettingsApi for StubApi {
        fn get_integration(
            &self,
            integration_id: String,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<Option<integration::Info>, String>> {
            let entry = self.integrations.lock().unwrap().get(&integration_id).cloned();
            Box::pin(async move { Ok(entry) })
        }

        fn activate_credential(&self, credential_id: String) -> BoxFuture<Result<(), String>> {
            self.activated.lock().unwrap().push(credential_id);
            Box::pin(async { Ok(()) })
        }

        fn remove_credential(&self, credential_id: String) -> BoxFuture<Result<(), String>> {
            let err = self.fail_remove_credential.lock().unwrap().clone();
            if let Some(message) = err {
                return Box::pin(async move { Err(message) });
            }
            self.removed_credentials.lock().unwrap().push(credential_id);
            Box::pin(async { Ok(()) })
        }

        fn remove_provider(
            &self,
            provider_id: String,
            dry_run: bool,
            _location: Option<LocationRef>,
        ) -> BoxFuture<Result<provider_removal::Result, String>> {
            self.remove_calls.lock().unwrap().push((provider_id.clone(), dry_run));
            let result = self
                .remove_preview
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| provider_removal::Result {
                    provider_id,
                    dry_run,
                    ..provider_removal::Result::default()
                });
            Box::pin(async move { Ok(result) })
        }
    }

    fn cred_conn(id: &str, label: &str, method: CredentialMethod) -> connection::Info {
        connection::Info::Credential(CredentialInfo {
            id: credential::ID(id.to_owned()),
            label: label.to_owned(),
            method,
        })
    }

    fn make_integration(id: &str, name: &str, connections: Vec<connection::Info>) -> integration::Info {
        integration::Info {
            id: IntegrationID::new(id),
            name: name.to_owned(),
            metadata: None,
            methods: Vec::new(),
            connections,
        }
    }

    fn make_provider(id: &str, name: &str, integration_id: Option<&str>, paid: bool) -> ProviderItem {
        ProviderItem {
            id: id.to_owned(),
            canonical: None,
            integration_id: integration_id.map(str::to_owned),
            name: name.to_owned(),
            source: Some(RuntimeProviderSource::Custom),
            models: BTreeMap::new(),
            paid,
        }
    }

    fn test_language() -> LanguageContext {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("settings.providers.tag.environment", "Environment"),
            ("provider.connect.method.apiKey", "API key"),
            ("settings.providers.tag.account", "Account"),
            ("settings.providers.tag.config", "Config"),
            ("settings.providers.tag.custom", "Custom"),
            ("settings.providers.tag.other", "Other"),
            ("settings.providers.tag.adminKey", "Admin key"),
            ("settings.providers.tag.standardKey", "Standard key"),
            ("provider.disconnect.toast.disconnected.title", "Disconnected {{provider}}"),
            ("provider.disconnect.toast.disconnected.description", "Removed {{provider}} credentials"),
            ("provider.disconnect.toast.noCredentials.description", "No credentials for {{provider}}"),
            ("settings.providers.account.switched.title", "Switched {{provider}}"),
            ("settings.providers.account.switched.description", "Active account {{account}}"),
            ("settings.providers.account.removed.title", "Removed {{account}}"),
            ("settings.providers.account.removed.description", "Updated {{provider}}"),
            ("settings.providers.remove.empty", "Nothing to remove for {{provider}}"),
            ("settings.providers.remove.removed.title", "Removed {{provider}}"),
            ("settings.providers.remove.removed.description", "Provider removed"),
        ]);
        lang
    }

    #[test]
    fn filters_console_transition_orders_opencode_go_and_popular_list_and_reconciles() {
        let lang = test_language();
        let api = Arc::new(StubApi::default());
        let snapshot_data = Arc::new(Mutex::new(ProviderSettingsSnapshot {
            language: shared_language(&lang),
            directory: None,
            api: api.clone(),
            providers: vec![
                make_provider("openai", "OpenAI", Some("openai"), true),
                make_provider("opencode", "OpenCode", Some("opencode"), false),
                make_provider("opencode-go", "OpenCode Go", Some("opencode"), true),
            ],
            integrations: vec![
                make_integration("openai", "OpenAI", vec![cred_conn("c1", "Work", CredentialMethod::Key)]),
                make_integration("opencode", "OpenCode", vec![cred_conn("c2", "API", CredentialMethod::Key)]),
                make_integration("red-router", "RedRouter", vec![]),
                make_integration("anthropic", "Anthropic", vec![]),
            ],
            roles: HashMap::from([("red-router".to_owned(), "admin".to_owned())]),
            selected: Some("opencode".to_owned()),
        }));
        let snap_ref = Arc::clone(&snapshot_data);
        let source = Arc::new(shared_source(move || snap_ref.lock().unwrap().clone()));
        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let toasts_cb = Arc::clone(&toasts);

        let controller = create_provider_settings_controller(ProviderSettingsServices {
            snapshot: source.clone(),
            connect: Arc::new(|_, on_connected, on_closed| {
                on_connected("openai".to_owned());
                on_closed();
            }),
            manage: Arc::new(|_, _, _| {}),
            refresh: Arc::new(|| Box::pin(async { Ok(()) })),
            notify: Arc::new(move |toast| toasts_cb.lock().unwrap().push(toast)),
            select: Arc::new(|_| {}),
            open_voice: None,
        });

        // opencode-go sorts first; opencode stays visible because console integration is connected.
        let avail_ids: Vec<String> = controller.available().into_iter().map(|p| p.id).collect();
        assert_eq!(avail_ids, vec!["opencode-go", "openai", "opencode"]);

        // Popular keeps opencode (API key is not OAuth, sorted first by IntegrationOrder.compare
        // because its credential connection places it in Connected category), followed by
        // unconnected red-router & anthropic in Popular rank order.
        let pop_ids: Vec<String> = controller
            .popular()
            .into_iter()
            .map(|i| i.id.as_str().to_owned())
            .collect();
        assert_eq!(pop_ids, vec!["opencode", "red-router", "anthropic"]);

        // While connecting a console provider without managed workspace group, free `opencode` is hidden.
        controller.update(|s| s.connecting = true);
        let transition_ids: Vec<String> = controller.available().into_iter().map(|p| p.id).collect();
        assert_eq!(transition_ids, vec!["opencode-go", "openai"]);
        controller.update(|s| s.connecting = false);

        // Source/type/disconnect/key_role/notes
        let openai = make_provider("openai", "OpenAI", Some("openai"), true);
        assert_eq!(controller.provider_source(&openai), Some(ProviderSource::Api));
        assert_eq!(controller.provider_type(&openai), "API key");
        assert!(controller.can_disconnect(&openai));
        assert!(controller.can_manage_accounts(&openai));
        assert_eq!(controller.note("github-copilot-enterprise"), Some("dialog.provider.copilot.note"));
        assert_eq!(controller.note("unknown"), None);

        let router = make_provider("red-router", "RedRouter", None, false);
        assert_eq!(controller.key_role(&router).as_deref(), Some("Admin key"));

        // Reconcile transitions Removing/Removed -> Absent when provider disappears, and clears when it returns.
        controller.update(|s| {
            s.disconnecting
                .insert("openai".to_owned(), ProviderDisconnectingStatus::Removed);
        });
        assert!(!controller.connected().iter().any(|p| p.id == "openai"));
        snapshot_data.lock().unwrap().providers.retain(|p| p.id != "openai");
        source.refresh();
        controller.reconcile();
        assert_eq!(
            controller.source().get_snapshot().disconnecting.get("openai"),
            Some(&ProviderDisconnectingStatus::Absent)
        );
        snapshot_data.lock().unwrap().providers.push(openai);
        source.refresh();
        controller.reconcile();
        assert!(!controller.source().get_snapshot().disconnecting.contains_key("openai"));
    }

    #[tokio::test]
    async fn handles_disconnect_activate_remove_account_and_provider_removal_preview() {
        let lang = test_language();
        let api = Arc::new(StubApi::default());
        let openai_integration = make_integration(
            "openai",
            "OpenAI",
            vec![
                cred_conn("cred_1", "Work", CredentialMethod::Key),
                cred_conn("cred_2", "Personal", CredentialMethod::Oauth),
                connection::Info::Env(EnvInfo {
                    name: "OPENAI_API_KEY".to_owned(),
                }),
            ],
        );
        api.integrations
            .lock()
            .unwrap()
            .insert("openai".to_owned(), openai_integration.clone());

        let snapshot_data = Arc::new(Mutex::new(ProviderSettingsSnapshot {
            language: shared_language(&lang),
            directory: Some("/repo".to_owned()),
            api: api.clone(),
            providers: vec![make_provider("openai", "OpenAI", Some("openai"), true)],
            integrations: vec![openai_integration],
            roles: HashMap::new(),
            selected: None,
        }));
        let snap_ref = Arc::clone(&snapshot_data);
        let source = Arc::new(shared_source(move || snap_ref.lock().unwrap().clone()));
        let toasts = Arc::new(Mutex::new(Vec::<AppToastOptions>::new()));
        let toasts_cb = Arc::clone(&toasts);
        let refresh_count = Arc::new(Mutex::new(0usize));
        let refresh_cb = Arc::clone(&refresh_count);

        let controller = create_provider_settings_controller(ProviderSettingsServices {
            snapshot: source,
            connect: Arc::new(|_, _, _| {}),
            manage: Arc::new(|_, _, _| {}),
            refresh: Arc::new(move || {
                *refresh_cb.lock().unwrap() += 1;
                Box::pin(async { Ok(()) })
            }),
            notify: Arc::new(move |toast| toasts_cb.lock().unwrap().push(toast)),
            select: Arc::new(|_| {}),
            open_voice: None,
        });

        let item = make_provider("openai", "OpenAI", Some("openai"), true);

        // Activating the already-active account is a no-op.
        controller
            .activate(
                &item,
                "OpenAI",
                &ProviderAccount {
                    id: "cred_1".to_owned(),
                    label: "Work".to_owned(),
                    method: "key".to_owned(),
                },
            )
            .await;
        assert!(api.activated.lock().unwrap().is_empty());

        // Activating the second account calls activate_credential, refreshes, notifies, and clears credential_id.
        controller
            .activate(
                &item,
                "OpenAI",
                &ProviderAccount {
                    id: "cred_2".to_owned(),
                    label: "Personal".to_owned(),
                    method: "oauth".to_owned(),
                },
            )
            .await;
        assert_eq!(*api.activated.lock().unwrap(), vec!["cred_2"]);
        assert_eq!(*refresh_count.lock().unwrap(), 1);
        assert_eq!(controller.source().get_snapshot().credential_id, None);
        assert_eq!(
            toasts.lock().unwrap().last().unwrap().title.as_deref(),
            Some("Switched OpenAI")
        );

        // Disconnect removes all credential connections (ignoring env) and marks status Removed.
        controller.disconnect(&item, "OpenAI").await;
        assert_eq!(
            controller.source().get_snapshot().disconnecting.get("openai"),
            Some(&ProviderDisconnectingStatus::Removed)
        );
        let mut removed = api.removed_credentials.lock().unwrap().clone();
        removed.sort();
        assert_eq!(removed, vec!["cred_1", "cred_2"]);

        // Empty removal preview notifies without opening confirmation state.
        controller.remove_provider(&item, "OpenAI").await;
        assert!(controller.source().get_snapshot().removal.is_none());
        assert_eq!(
            toasts.lock().unwrap().last().unwrap().title.as_deref(),
            Some("Nothing to remove for OpenAI")
        );

        // Non-empty removal preview stores confirmation, and confirm_removal executes dryRun=false.
        *api.remove_preview.lock().unwrap() = Some(provider_removal::Result {
            provider_id: "openai".to_owned(),
            dry_run: true,
            removed: provider_removal::RemovedSummary {
                credentials: 1,
                ..provider_removal::RemovedSummary::default()
            },
            ..provider_removal::Result::default()
        });
        controller.remove_provider(&item, "OpenAI").await;
        assert!(controller.source().get_snapshot().removal.is_some());
        assert!(controller.confirm_removal().await);
        assert!(controller.source().get_snapshot().removal.is_none());
        assert_eq!(
            *api.remove_calls.lock().unwrap(),
            vec![
                ("openai".to_owned(), true),
                ("openai".to_owned(), true),
                ("openai".to_owned(), false),
            ]
        );
    }
}
