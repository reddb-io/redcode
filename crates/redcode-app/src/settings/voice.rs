//! 1:1 headless port of `packages/app/src/settings/voice.tsx`.
//!
//! Provides the server-scoped `SettingsVoice` selector, `VoiceSettingsController`
//! (microphone inventory, provider/connection/model configuration, model discovery,
//! validation, auto-save rules, and key rotation/removal), and
//! `VoiceSettingsTestController` (microphone level monitor and live/batch test
//! dictation state machine) without DOM or JSX dependencies (Rule 6, Rule 8).

use std::cell::RefCell;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::runtime::server::registry::{ServerConnection, ServerConnectionAny};
use crate::schema::connection::{EnvInfo, Ref as ConnectionRef};
use crate::schema::credential;
use crate::schema::voice::{
    ConnectInput, Model as VoiceModel, ModelsInput, SavedConnection, Settings as VoiceSettingsData,
    VoiceMode, VoiceProvider,
};
use crate::settings::servers::inventory::SettingsServer;
use crate::shell::errors::description::error_status;
use crate::util::voice_input::{
    AbortHandle, BoxFuture, DraftSnapshot, RealtimeFactory, RecorderFactory, VoiceError,
    VoiceInputConfig, VoiceInputController, VoiceOpError, VoicePhase, VoiceState,
    create_voice_input,
};
use crate::util::voice_realtime::VoiceRealtimeAccess;
use crate::util::voice_recorder::{compute_level, voice_audio_base64};

pub const VOICE_INTEGRATION_ID: &str = "redcode-voice";
pub const VOICE_AUTO_SAVE_DEBOUNCE_MS: u64 = 800;
pub const VOICE_TEST_DRAFT_OWNER: &str = "settings-test";

pub const MSG_MICROPHONE_UNAVAILABLE: &str = "Media devices are unavailable in this client.";
pub const MSG_MICROPHONE_DENIED: &str = "Microphone permission denied.";
pub const MSG_MICROPHONE_DEFAULT: &str = "System default";
pub const MSG_MICROPHONE_MISSING: &str = "Previously selected microphone unavailable";
pub const MSG_SETTINGS_SAVED: &str = "Voice settings saved";
pub const MSG_KEY_UPDATED: &str = "Voice key updated";
pub const MSG_KEY_REMOVED: &str = "Voice key deleted";

/// Default transcription model when switching voice providers.
pub const fn default_model_for_provider(provider: VoiceProvider) -> &'static str {
    match provider {
        VoiceProvider::Elevenlabs => "scribe_v2",
        VoiceProvider::Openrouter => "elevenlabs/scribe-v2",
        VoiceProvider::Deepgram => "nova-3",
        VoiceProvider::Openai | VoiceProvider::OpenaiCompatible => "gpt-4o-mini-transcribe",
    }
}

/// Default connection label when clicking "Add key" for a provider.
pub const fn default_new_connection_label(provider: VoiceProvider) -> &'static str {
    match provider {
        VoiceProvider::Elevenlabs => "ElevenLabs",
        _ => "Voice",
    }
}

/// English error message matching `voice.error.*` in `en.ts`.
pub const fn voice_error_message(error: VoiceError) -> &'static str {
    match error {
        VoiceError::Permission => "Allow microphone access in system settings.",
        VoiceError::Unavailable => "Microphone or voice settings unavailable.",
        VoiceError::Capture => "Could not record audio. Check your microphone.",
        VoiceError::Transcription => "Transcription failed. Check voice settings or retry.",
        VoiceError::Changed => "Draft changed. Copy the transcript to keep it.",
        VoiceError::Empty => "No speech detected. Try recording again.",
    }
}

/// Headless server-selection state mirroring exported `SettingsVoice`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsVoice {
    servers: Vec<SettingsServer>,
    source: Option<ServerConnectionAny>,
    preferred: Option<String>,
    chosen: Option<String>,
}

impl SettingsVoice {
    pub fn new(
        servers: Vec<SettingsServer>,
        source: Option<ServerConnectionAny>,
        preferred: Option<String>,
    ) -> Self {
        Self {
            servers,
            source,
            preferred,
            chosen: None,
        }
    }

    pub fn servers(&self) -> &[SettingsServer] {
        &self.servers
    }

    pub fn set_servers(&mut self, servers: Vec<SettingsServer>) {
        self.servers = servers;
    }

    pub fn set_source(&mut self, source: Option<ServerConnectionAny>) {
        self.source = source;
    }

    pub fn set_preferred(&mut self, preferred: Option<String>) {
        self.preferred = preferred;
    }

    pub fn chosen(&self) -> Option<&str> {
        self.chosen.as_deref()
    }

    /// Mirrors `setChosen(event.currentTarget.value || undefined)`.
    pub fn set_chosen(&mut self, key: Option<&str>) {
        self.chosen = key.filter(|k| !k.is_empty()).map(str::to_owned);
    }

    pub fn show_server_selector(&self) -> bool {
        self.servers.len() > 1
    }

    /// Mirrors `selected` memo in `SettingsVoice`.
    pub fn selected(&self) -> Option<&SettingsServer> {
        let key: Option<String> = self
            .chosen
            .clone()
            .or_else(|| self.preferred.clone())
            .or_else(|| {
                if let Some(ref source) = self.source {
                    Some(ServerConnection::key(source).as_str().to_owned())
                } else if self.servers.len() == 1 {
                    Some(self.servers[0].key.as_str().to_owned())
                } else {
                    None
                }
            });
        let target = key?;
        self.servers
            .iter()
            .find(|server| server.key.as_str() == target)
    }

    pub fn selected_connection(&self) -> Option<&ServerConnectionAny> {
        self.selected().and_then(|server| server.connection.as_ref())
    }
}

/// Headless representation of `MediaDeviceInfo`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioInputDevice {
    pub device_id: String,
    pub label: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MicrophoneOption {
    pub value: String,
    pub label: String,
    pub missing: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MicrophoneState {
    pub devices: Vec<AudioInputDevice>,
    pub error: String,
    pub loading: bool,
}

impl MicrophoneState {
    pub fn is_empty(&self) -> bool {
        !self.loading && self.error.is_empty() && self.devices.is_empty()
    }

    pub fn has_missing_selected(&self, selected_device: &str) -> bool {
        !selected_device.is_empty()
            && !self
                .devices
                .iter()
                .any(|device| device.device_id == selected_device)
    }

    /// Produces the dropdown options matching the `<select>` in `VoiceSettings`.
    pub fn options(&self, selected_device: &str) -> Vec<MicrophoneOption> {
        let mut out = vec![MicrophoneOption {
            value: String::new(),
            label: MSG_MICROPHONE_DEFAULT.to_owned(),
            missing: false,
        }];
        if self.has_missing_selected(selected_device) {
            out.push(MicrophoneOption {
                value: selected_device.to_owned(),
                label: MSG_MICROPHONE_MISSING.to_owned(),
                missing: true,
            });
        }
        for (index, device) in self
            .devices
            .iter()
            .filter(|d| !d.device_id.is_empty() && d.device_id != "default")
            .enumerate()
        {
            let label = if device.label.is_empty() {
                format!("Microphone {}", index + 1)
            } else {
                device.label.clone()
            };
            out.push(MicrophoneOption {
                value: device.device_id.clone(),
                label,
                missing: false,
            });
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceLoadError {
    Unsupported,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VoiceModelDiscoveryStatus {
    #[default]
    Idle,
    Loading,
    Loaded,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VoiceAutoSaveStatus {
    Manual,
    Saving,
    Saved,
    Pending,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceFormState {
    pub provider: VoiceProvider,
    pub mode: VoiceMode,
    pub model: String,
    pub connection: String,
    pub binding: String,
    pub base_url: String,
    pub language: String,
    pub key: String,
    pub label: String,
    pub saving: bool,
    pub failed: String,
    pub load_error: Option<VoiceLoadError>,
    pub load_detail: String,
}

impl Default for VoiceFormState {
    fn default() -> Self {
        Self {
            provider: VoiceProvider::Openai,
            mode: VoiceMode::Batch,
            model: default_model_for_provider(VoiceProvider::Openai).to_owned(),
            connection: String::new(),
            binding: String::new(),
            base_url: String::new(),
            language: String::new(),
            key: String::new(),
            label: String::new(),
            saving: false,
            failed: String::new(),
            load_error: None,
            load_detail: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceApiError {
    pub message: String,
    pub status: Option<u16>,
    pub raw: Option<Value>,
}

impl VoiceApiError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status: None,
            raw: None,
        }
    }

    pub fn with_status(message: impl Into<String>, status: u16) -> Self {
        Self {
            message: message.into(),
            status: Some(status),
            raw: None,
        }
    }

    pub fn with_raw(message: impl Into<String>, raw: Value) -> Self {
        Self {
            message: message.into(),
            status: None,
            raw: Some(raw),
        }
    }

    pub fn resolved_status(&self) -> Option<u16> {
        self.status
            .or_else(|| self.raw.as_ref().and_then(error_status))
    }
}

/// Minimal config-entry projection read by `VoiceSettings` and `VoiceSettingsTest`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoiceConfigEntry {
    Document { voice: Option<VoiceSettingsData> },
    Other,
}

pub fn extract_active_voice(entries: &[VoiceConfigEntry]) -> Option<VoiceSettingsData> {
    entries
        .iter()
        .filter_map(|entry| match entry {
            VoiceConfigEntry::Document { voice } => voice.clone(),
            VoiceConfigEntry::Other => None,
        })
        .next_back()
}

pub fn encode_connection_ref(connection: &str) -> Option<ConnectionRef> {
    if connection.is_empty() || connection == "new" {
        return None;
    }
    if let Some(name) = connection.strip_prefix("env:") {
        return Some(ConnectionRef::Env(EnvInfo {
            name: name.to_owned(),
        }));
    }
    Some(ConnectionRef::Credential {
        id: credential::ID(connection.to_owned()),
    })
}

pub fn decode_connection_ref(connection: Option<&ConnectionRef>) -> (String, String) {
    match connection {
        Some(ConnectionRef::Credential { id }) => (id.as_str().to_owned(), String::new()),
        Some(ConnectionRef::Env(env)) => (format!("env:{}", env.name), env.name.clone()),
        None => (String::new(), String::new()),
    }
}

fn trimmed_non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Abstract server API subset required by voice settings and dictation tests.
pub trait VoiceServerApi {
    fn get_config(&self) -> BoxFuture<Result<Vec<VoiceConfigEntry>, VoiceApiError>>;
    fn update_voice_config(&self, voice: VoiceSettingsData) -> BoxFuture<Result<(), VoiceApiError>>;
    fn list_connections(&self) -> BoxFuture<Result<Vec<SavedConnection>, VoiceApiError>>;
    fn connect(&self, input: ConnectInput) -> BoxFuture<Result<SavedConnection, VoiceApiError>>;
    fn list_models(&self, input: ModelsInput) -> BoxFuture<Result<Vec<VoiceModel>, VoiceApiError>>;
    fn update_credential(
        &self,
        credential_id: credential::ID,
        key: String,
    ) -> BoxFuture<Result<(), VoiceApiError>>;
    fn remove_credential(
        &self,
        credential_id: credential::ID,
    ) -> BoxFuture<Result<(), VoiceApiError>>;
    fn realtime_access(&self) -> BoxFuture<Result<VoiceRealtimeAccess, VoiceApiError>>;
    fn transcribe(
        &self,
        audio_base64: String,
        signal: AbortHandle,
    ) -> BoxFuture<Result<String, VoiceApiError>>;
}

/// Abstract media device enumerator mirroring `navigator.mediaDevices.enumerateDevices`.
pub type EnumerateDevicesFn = Rc<dyn Fn() -> BoxFuture<Result<Vec<AudioInputDevice>, String>>>;

/// Headless controller mirroring `VoiceSettings`.
pub struct VoiceSettingsController {
    api: Option<Rc<dyn VoiceServerApi>>,
    enumerate_devices: Option<EnumerateDevicesFn>,
    microphone: MicrophoneState,
    form: VoiceFormState,
    connections: Option<Vec<SavedConnection>>,
    loading_data: bool,
    saved_fingerprint: String,
    configured: bool,
    editing_key: String,
    replacement_key: String,
    removing_key: String,
    models: Vec<VoiceModel>,
    model_search: String,
    model_status: VoiceModelDiscoveryStatus,
    model_error: String,
    toasts: Vec<String>,
}

impl Default for VoiceSettingsController {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl VoiceSettingsController {
    pub fn new(
        api: Option<Rc<dyn VoiceServerApi>>,
        enumerate_devices: Option<EnumerateDevicesFn>,
    ) -> Self {
        Self {
            api,
            enumerate_devices,
            microphone: MicrophoneState::default(),
            form: VoiceFormState::default(),
            connections: None,
            loading_data: false,
            saved_fingerprint: String::new(),
            configured: false,
            editing_key: String::new(),
            replacement_key: String::new(),
            removing_key: String::new(),
            models: Vec::new(),
            model_search: String::new(),
            model_status: VoiceModelDiscoveryStatus::Idle,
            model_error: String::new(),
            toasts: Vec::new(),
        }
    }

    pub fn has_api(&self) -> bool {
        self.api.is_some()
    }

    pub fn microphone(&self) -> &MicrophoneState {
        &self.microphone
    }

    pub fn form(&self) -> &VoiceFormState {
        &self.form
    }

    pub fn connections(&self) -> Option<&[SavedConnection]> {
        self.connections.as_deref()
    }

    pub fn loading_data(&self) -> bool {
        self.loading_data
    }

    pub fn configured(&self) -> bool {
        self.configured
    }

    pub fn saved_fingerprint(&self) -> &str {
        &self.saved_fingerprint
    }

    pub fn editing_key(&self) -> &str {
        &self.editing_key
    }

    pub fn replacement_key(&self) -> &str {
        &self.replacement_key
    }

    pub fn removing_key(&self) -> &str {
        &self.removing_key
    }

    pub fn models(&self) -> &[VoiceModel] {
        &self.models
    }

    pub fn model_search(&self) -> &str {
        &self.model_search
    }

    pub fn model_status(&self) -> VoiceModelDiscoveryStatus {
        self.model_status
    }

    pub fn model_error(&self) -> &str {
        &self.model_error
    }

    pub fn toasts(&self) -> &[String] {
        &self.toasts
    }

    pub fn take_toasts(&mut self) -> Vec<String> {
        std::mem::take(&mut self.toasts)
    }

    pub fn model_scope(&self) -> String {
        serde_json::to_string(&(self.form.provider, &self.form.connection, &self.form.base_url))
            .unwrap_or_default()
    }

    pub fn fingerprint(&self) -> String {
        serde_json::to_string(&(
            self.form.provider,
            self.form.mode,
            &self.form.model,
            &self.form.connection,
            &self.form.base_url,
            &self.form.language,
            &self.form.key,
            &self.form.label,
        ))
        .unwrap_or_default()
    }

    fn reset_model_discovery(&mut self) {
        self.models.clear();
        self.model_status = VoiceModelDiscoveryStatus::Idle;
        self.model_error.clear();
        self.model_search.clear();
    }

    fn update_with_scope_check(&mut self, mutate: impl FnOnce(&mut VoiceFormState)) {
        let before = self.model_scope();
        mutate(&mut self.form);
        if self.model_scope() != before {
            self.reset_model_discovery();
        }
    }

    pub fn set_provider(&mut self, provider: VoiceProvider) {
        self.update_with_scope_check(|form| {
            form.provider = provider;
            form.mode = VoiceMode::Batch;
            form.model = default_model_for_provider(provider).to_owned();
            form.connection.clear();
            form.base_url.clear();
            form.key.clear();
        });
    }

    pub fn set_mode(&mut self, mode: VoiceMode) {
        self.form.mode = mode;
    }

    pub fn set_model(&mut self, model: impl Into<String>) {
        self.form.model = model.into();
    }

    pub fn set_connection(&mut self, connection: impl Into<String>) {
        let next = connection.into();
        self.update_with_scope_check(|form| {
            form.connection = next;
            form.key.clear();
        });
    }

    pub fn start_new_connection(&mut self) {
        let default_label = default_new_connection_label(self.form.provider);
        self.update_with_scope_check(|form| {
            form.connection = "new".to_owned();
            form.key.clear();
            form.label = default_label.to_owned();
        });
    }

    pub fn set_base_url(&mut self, base_url: impl Into<String>) {
        let next = base_url.into();
        self.update_with_scope_check(|form| {
            form.base_url = next;
        });
    }

    pub fn set_language(&mut self, language: impl Into<String>) {
        self.form.language = language.into();
    }

    pub fn set_label(&mut self, label: impl Into<String>) {
        self.form.label = label.into();
    }

    pub fn set_key(&mut self, key: impl Into<String>) {
        self.form.key = key.into();
    }

    pub fn set_model_search(&mut self, search: impl Into<String>) {
        self.model_search = search.into();
    }

    pub fn begin_edit_key(&mut self, id: impl Into<String>) {
        self.editing_key = id.into();
        self.replacement_key.clear();
        self.removing_key.clear();
    }

    pub fn set_replacement_key(&mut self, value: impl Into<String>) {
        self.replacement_key = value.into();
    }

    pub fn cancel_edit_key(&mut self) {
        self.editing_key.clear();
        self.replacement_key.clear();
    }

    pub fn begin_remove_key(&mut self, id: impl Into<String>) {
        self.removing_key = id.into();
        self.editing_key.clear();
        self.replacement_key.clear();
    }

    pub fn cancel_remove_key(&mut self) {
        self.removing_key.clear();
    }

    pub fn managed_voice_keys(&self) -> Vec<&SavedConnection> {
        self.connections
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|entry| entry.integration_id.as_str() == VOICE_INTEGRATION_ID)
            .collect()
    }

    pub fn has_managed_voice_keys(&self) -> bool {
        !self.managed_voice_keys().is_empty()
    }

    pub fn can_discover_models(&self) -> bool {
        self.model_status != VoiceModelDiscoveryStatus::Loading && self.form.connection != "new"
    }

    pub fn filtered_models(&self) -> Vec<&VoiceModel> {
        let query = self.model_search.to_lowercase();
        self.models
            .iter()
            .filter(|model| {
                format!("{} {}", model.name, model.id)
                    .to_lowercase()
                    .contains(&query)
            })
            .collect()
    }

    /// Exact inverse of the Save button `disabled` predicate in `VoiceSettings`.
    pub fn can_save(&self) -> bool {
        if self.api.is_none()
            || self.loading_data
            || self.form.load_error.is_some()
            || self.form.saving
            || self.form.model.trim().is_empty()
        {
            return false;
        }
        if self.form.connection == "new"
            && (self.form.key.trim().is_empty() || self.form.label.trim().is_empty())
        {
            return false;
        }
        if self.form.provider != VoiceProvider::OpenaiCompatible && self.form.connection.is_empty()
        {
            return false;
        }
        if self.form.provider == VoiceProvider::OpenaiCompatible
            && self.form.base_url.trim().is_empty()
        {
            return false;
        }
        true
    }

    /// Exact guard for debounced auto-save and cleanup flush in `VoiceSettings`.
    pub fn should_auto_save(&self) -> bool {
        self.configured
            && !self.form.saving
            && self.form.load_error.is_none()
            && self.form.failed.is_empty()
            && self.fingerprint() != self.saved_fingerprint
            && self.form.connection != "new"
            && !self.form.model.trim().is_empty()
            && if self.form.provider == VoiceProvider::OpenaiCompatible {
                !self.form.base_url.trim().is_empty()
            } else {
                !self.form.connection.is_empty()
            }
    }

    pub fn auto_save_status(&self) -> VoiceAutoSaveStatus {
        if !self.configured || self.form.connection == "new" {
            VoiceAutoSaveStatus::Manual
        } else if self.form.saving {
            VoiceAutoSaveStatus::Saving
        } else if self.saved_fingerprint == self.fingerprint() {
            VoiceAutoSaveStatus::Saved
        } else {
            VoiceAutoSaveStatus::Pending
        }
    }

    /// Exact `enabled` prop passed from `VoiceSettings` to `VoiceSettingsTest`.
    pub fn test_enabled(&self) -> bool {
        self.api.is_some()
            && self.configured
            && !self.saved_fingerprint.is_empty()
            && self.saved_fingerprint == self.fingerprint()
            && !self.form.saving
            && self.form.load_error.is_none()
    }

    pub fn build_settings_payload(&self, resolved_connection: &str) -> VoiceSettingsData {
        let mode = if self.form.provider == VoiceProvider::Elevenlabs
            && self.form.mode == VoiceMode::Realtime
        {
            Some(VoiceMode::Realtime)
        } else {
            None
        };
        VoiceSettingsData {
            provider: self.form.provider,
            mode,
            model: self.form.model.trim().to_owned(),
            connection: encode_connection_ref(resolved_connection),
            base_url: trimmed_non_empty(&self.form.base_url),
            language: trimmed_non_empty(&self.form.language),
        }
    }

    pub async fn refresh_microphones(&mut self) {
        let Some(ref enumerate) = self.enumerate_devices else {
            self.microphone.error = MSG_MICROPHONE_UNAVAILABLE.to_owned();
            return;
        };
        self.microphone.loading = true;
        self.microphone.error.clear();
        match enumerate().await {
            Ok(devices) => {
                self.microphone.devices = devices
                    .into_iter()
                    .filter(|device| device.kind == "audioinput")
                    .collect();
                self.microphone.loading = false;
            }
            Err(error) => {
                self.microphone.loading = false;
                self.microphone.error = error;
            }
        }
    }

    pub async fn load(&mut self) -> Option<Vec<SavedConnection>> {
        let api = self.api.clone()?;
        self.loading_data = true;
        self.form.load_error = None;
        self.form.load_detail.clear();

        let (entries_res, connections_res) =
            tokio::join!(api.get_config(), api.list_connections());

        let (entries, connections) = match (entries_res, connections_res) {
            (Ok(entries), Ok(connections)) => (entries, connections),
            (Err(err), _) | (_, Err(err)) => {
                self.form.load_error = Some(if err.resolved_status() == Some(404) {
                    VoiceLoadError::Unsupported
                } else {
                    VoiceLoadError::Failed
                });
                self.form.load_detail = err.message;
                self.loading_data = false;
                return None;
            }
        };

        let voice = extract_active_voice(&entries);
        if let Some(ref v) = voice {
            let (connection, binding) = decode_connection_ref(v.connection.as_ref());
            let before_scope = self.model_scope();
            self.form.provider = v.provider;
            self.form.mode = v.mode.unwrap_or(VoiceMode::Batch);
            self.form.model = v.model.clone();
            self.form.connection = connection;
            self.form.binding = binding;
            self.form.base_url = v.base_url.clone().unwrap_or_default();
            self.form.language = v.language.clone().unwrap_or_default();
            if self.model_scope() != before_scope {
                self.reset_model_discovery();
            }
        }
        self.configured = voice.is_some();
        self.saved_fingerprint = self.fingerprint();
        self.connections = Some(connections.clone());
        self.loading_data = false;
        Some(connections)
    }

    pub async fn discover_models(&mut self) {
        let Some(api) = self.api.clone() else {
            return;
        };
        let scope = self.model_scope();
        self.model_status = VoiceModelDiscoveryStatus::Loading;
        let input = ModelsInput {
            provider: self.form.provider,
            connection: encode_connection_ref(&self.form.connection),
            base_url: trimmed_non_empty(&self.form.base_url),
        };
        match api.list_models(input).await {
            Ok(entries) => {
                if scope != self.model_scope() {
                    return;
                }
                self.models = entries;
                self.model_search.clear();
                self.model_status = VoiceModelDiscoveryStatus::Loaded;
            }
            Err(err) => {
                if scope != self.model_scope() {
                    return;
                }
                self.model_error = err.message;
                self.model_status = VoiceModelDiscoveryStatus::Error;
            }
        }
    }

    pub async fn save(&mut self, automatic: bool) {
        let Some(api) = self.api.clone() else {
            return;
        };
        self.form.saving = true;
        self.form.failed.clear();

        let connection = if self.form.connection == "new" {
            let input = ConnectInput {
                label: self.form.label.trim().to_owned(),
                key: self.form.key.trim().to_owned(),
            };
            match api.connect(input).await {
                Ok(entry) => {
                    let id = entry.id.as_str().to_owned();
                    self.connections.get_or_insert_with(Vec::new).push(entry);
                    self.update_with_scope_check(|form| {
                        form.connection = id.clone();
                        form.key.clear();
                    });
                    id
                }
                Err(err) => {
                    self.form.failed = err.message;
                    self.form.saving = false;
                    return;
                }
            }
        } else {
            self.form.connection.clone()
        };

        let payload = self.build_settings_payload(&connection);
        match api.update_voice_config(payload).await {
            Ok(()) => {
                self.saved_fingerprint = self.fingerprint();
                self.configured = true;
                self.form.saving = false;
                if !automatic {
                    self.toasts.push(MSG_SETTINGS_SAVED.to_owned());
                }
            }
            Err(err) => {
                self.form.saving = false;
                self.form.failed = err.message;
            }
        }
    }

    pub async fn flush_on_cleanup(&mut self) {
        if self.should_auto_save() {
            self.save(true).await;
        }
    }

    pub async fn rotate_key(&mut self, id: credential::ID) {
        let Some(api) = self.api.clone() else {
            return;
        };
        let replacement = self.replacement_key.trim().to_owned();
        if replacement.is_empty() {
            return;
        }
        self.form.saving = true;
        self.form.failed.clear();
        match api.update_credential(id, replacement).await {
            Ok(()) => {
                self.editing_key.clear();
                self.replacement_key.clear();
                self.toasts.push(MSG_KEY_UPDATED.to_owned());
            }
            Err(err) => {
                self.form.failed = err.message;
            }
        }
        self.form.saving = false;
    }

    pub async fn remove_key(&mut self, id: credential::ID) {
        let Some(api) = self.api.clone() else {
            return;
        };
        self.form.saving = true;
        self.form.failed.clear();

        let result: Result<(), VoiceApiError> = async {
            let entries = api.get_config().await?;
            if let Some(mut active) = extract_active_voice(&entries)
                && matches!(
                    &active.connection,
                    Some(ConnectionRef::Credential { id: active_id }) if active_id == &id
                )
            {
                active.connection = None;
                api.update_voice_config(active).await?;
                self.configured = false;
            }
            api.remove_credential(id.clone()).await?;
            Ok(())
        }
        .await;

        match result {
            Ok(()) => {
                if let Some(ref mut list) = self.connections {
                    list.retain(|entry| entry.id != id);
                }
                if self.form.connection == id.as_str() {
                    self.update_with_scope_check(|form| {
                        form.connection.clear();
                        form.key.clear();
                    });
                }
                self.removing_key.clear();
                self.toasts.push(MSG_KEY_REMOVED.to_owned());
            }
            Err(err) => {
                self.form.failed = err.message;
            }
        }
        self.form.saving = false;
    }
}

/// Active microphone level monitor handle returned by a native audio host.
pub trait VoiceMonitorHandle {
    fn stop(&mut self);
}

pub type MonitorLevelCallback = Box<dyn FnMut(f64)>;

/// Host interface mirroring `navigator.mediaDevices.getUserMedia` + `AudioContext` analyser.
pub trait VoiceMonitorHost {
    fn start(
        &self,
        device: Option<String>,
        on_level: MonitorLevelCallback,
    ) -> BoxFuture<Result<Box<dyn VoiceMonitorHandle>, String>>;
}

pub type RequestMicrophoneFn = Rc<dyn Fn() -> BoxFuture<bool>>;
pub type OnMicrophoneAccessFn = Rc<dyn Fn()>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct VoiceMonitorState {
    pub active: bool,
    pub loading: bool,
    pub level: f64,
    pub error: String,
}

pub struct VoiceSettingsTestConfig {
    pub api: Option<Rc<dyn VoiceServerApi>>,
    pub device: String,
    pub recorder: RecorderFactory,
    pub realtime: Option<RealtimeFactory>,
    pub monitor_host: Option<Rc<dyn VoiceMonitorHost>>,
    pub request_microphone: Option<RequestMicrophoneFn>,
    pub on_microphone_access: Option<OnMicrophoneAccessFn>,
}

struct VoiceSettingsTestInner {
    device: String,
    state: VoiceState,
    transcript: String,
    detail: String,
    monitor: VoiceMonitorState,
    monitor_handle: Option<Box<dyn VoiceMonitorHandle>>,
    monitor_generation: u64,
}

/// Headless controller mirroring `VoiceSettingsTest`.
pub struct VoiceSettingsTestController {
    inner: Rc<RefCell<VoiceSettingsTestInner>>,
    voice: VoiceInputController,
    monitor_host: Option<Rc<dyn VoiceMonitorHost>>,
    request_microphone: Option<RequestMicrophoneFn>,
    on_microphone_access: Option<OnMicrophoneAccessFn>,
}

impl VoiceSettingsTestController {
    pub fn new(config: VoiceSettingsTestConfig) -> Self {
        let inner = Rc::new(RefCell::new(VoiceSettingsTestInner {
            device: config.device,
            state: VoiceState::default(),
            transcript: String::new(),
            detail: String::new(),
            monitor: VoiceMonitorState::default(),
            monitor_handle: None,
            monitor_generation: 0,
        }));

        let api_prepare = config.api.clone();
        let req_mic_prepare = config.request_microphone.clone();
        let inner_prepare = Rc::clone(&inner);

        let api_transcribe = config.api.clone();
        let inner_transcribe = Rc::clone(&inner);

        let inner_insert = Rc::clone(&inner);
        let inner_change = Rc::clone(&inner);

        let voice = create_voice_input(VoiceInputConfig {
            recorder: config.recorder,
            realtime: config.realtime,
            read: Box::new(|| DraftSnapshot {
                owner: VOICE_TEST_DRAFT_OWNER.to_owned(),
                revision: String::new(),
            }),
            prepare: Box::new(move || {
                let api = api_prepare.clone();
                let req_mic = req_mic_prepare.clone();
                let state_ref = Rc::clone(&inner_prepare);
                Box::pin(async move {
                    let Some(api) = api else {
                        return Err(VoiceOpError::new("unavailable"));
                    };
                    if let Some(request) = req_mic
                        && !request().await
                    {
                        return Err(VoiceOpError::dom(
                            "NotAllowedError",
                            "Microphone permission denied",
                        ));
                    }
                    let entries = api
                        .get_config()
                        .await
                        .map_err(|err| VoiceOpError::new(err.message))?;
                    let Some(selected) = extract_active_voice(&entries) else {
                        return Err(VoiceOpError::new("unavailable"));
                    };
                    if selected.provider == VoiceProvider::Elevenlabs
                        && selected.mode == Some(VoiceMode::Realtime)
                    {
                        match api.realtime_access().await {
                            Ok(access) => Ok(Some(access)),
                            Err(err) => {
                                state_ref.borrow_mut().detail = err.message.clone();
                                Err(VoiceOpError::new(err.message))
                            }
                        }
                    } else {
                        Ok(None)
                    }
                })
            }),
            transcribe: Box::new(move |audio, signal| {
                let api = api_transcribe.clone();
                let state_ref = Rc::clone(&inner_transcribe);
                Box::pin(async move {
                    let Some(api) = api else {
                        return Err(VoiceOpError::new("unavailable"));
                    };
                    let encoded = voice_audio_base64(&audio);
                    match api.transcribe(encoded, signal).await {
                        Ok(text) => Ok(text),
                        Err(err) => {
                            state_ref.borrow_mut().detail = err.message.clone();
                            Err(VoiceOpError::new(err.message))
                        }
                    }
                })
            }),
            insert: Box::new(move |text| {
                inner_insert.borrow_mut().transcript = text;
            }),
            change: Box::new(move |next| {
                inner_change.borrow_mut().state = next.clone();
            }),
        });

        Self {
            inner,
            voice,
            monitor_host: config.monitor_host,
            request_microphone: config.request_microphone,
            on_microphone_access: config.on_microphone_access,
        }
    }

    pub fn state(&self) -> VoiceState {
        self.inner.borrow().state.clone()
    }

    pub fn transcript(&self) -> String {
        self.inner.borrow().transcript.clone()
    }

    pub fn detail(&self) -> String {
        self.inner.borrow().detail.clone()
    }

    pub fn monitor(&self) -> VoiceMonitorState {
        self.inner.borrow().monitor.clone()
    }

    pub fn device(&self) -> String {
        self.inner.borrow().device.clone()
    }

    pub fn busy(&self) -> bool {
        matches!(
            self.inner.borrow().state.phase,
            VoicePhase::Preparing | VoicePhase::Recording | VoicePhase::Transcribing
        )
    }

    pub fn active_meter_level(&self) -> f64 {
        let guard = self.inner.borrow();
        if guard.monitor.active {
            guard.monitor.level
        } else {
            guard.state.level
        }
    }

    pub fn can_toggle_monitor(&self) -> bool {
        !self.inner.borrow().monitor.loading && !self.busy()
    }

    pub fn can_toggle_record(&self, enabled: bool) -> bool {
        self.inner.borrow().state.phase == VoicePhase::Recording || (enabled && !self.busy())
    }

    /// Mirrors `state.error === "capture" && detail() ? "transcription" : state.error`.
    pub fn effective_error(&self) -> Option<VoiceError> {
        let guard = self.inner.borrow();
        match guard.state.error {
            Some(VoiceError::Capture) if !guard.detail.is_empty() => {
                Some(VoiceError::Transcription)
            }
            other => other,
        }
    }

    pub fn effective_error_detail(&self) -> Option<String> {
        let guard = self.inner.borrow();
        guard.state.error.as_ref()?;
        if let Some(ref detail) = guard.state.detail
            && !detail.is_empty()
        {
            return Some(detail.clone());
        }
        if !guard.detail.is_empty() {
            return Some(guard.detail.clone());
        }
        None
    }

    pub fn effective_transcript(&self) -> Option<String> {
        let guard = self.inner.borrow();
        if !guard.transcript.is_empty() {
            return Some(guard.transcript.clone());
        }
        guard
            .state
            .transcript
            .as_ref()
            .filter(|t| !t.is_empty())
            .cloned()
    }

    pub fn stop_monitor(&self) {
        let mut guard = self.inner.borrow_mut();
        guard.monitor_generation = guard.monitor_generation.wrapping_add(1);
        if let Some(mut handle) = guard.monitor_handle.take() {
            handle.stop();
        }
        guard.monitor.active = false;
        guard.monitor.loading = false;
        guard.monitor.level = 0.0;
    }

    pub fn push_monitor_samples(&self, samples: &[f32]) {
        let mut guard = self.inner.borrow_mut();
        if guard.monitor.active {
            guard.monitor.level = compute_level(samples);
        }
    }

    pub async fn start_monitor(&self) {
        self.stop_monitor();
        let (current, device) = {
            let mut guard = self.inner.borrow_mut();
            guard.monitor.loading = true;
            guard.monitor.error.clear();
            let device = (!guard.device.is_empty()).then(|| guard.device.clone());
            (guard.monitor_generation, device)
        };

        let result: Result<Box<dyn VoiceMonitorHandle>, String> = async {
            if let Some(ref request) = self.request_microphone
                && !request().await
            {
                return Err(MSG_MICROPHONE_DENIED.to_owned());
            }
            let Some(ref host) = self.monitor_host else {
                return Err(MSG_MICROPHONE_UNAVAILABLE.to_owned());
            };
            let level_ref = Rc::clone(&self.inner);
            let handle = host
                .start(
                    device,
                    Box::new(move |level| {
                        let mut guard = level_ref.borrow_mut();
                        if guard.monitor_generation == current && guard.monitor.active {
                            guard.monitor.level = level.clamp(0.0, 1.0);
                        }
                    }),
                )
                .await?;
            if let Some(ref cb) = self.on_microphone_access {
                cb();
            }
            Ok(handle)
        }
        .await;

        match result {
            Ok(mut handle) => {
                let mut guard = self.inner.borrow_mut();
                if current != guard.monitor_generation {
                    handle.stop();
                    return;
                }
                guard.monitor_handle = Some(handle);
                guard.monitor.loading = false;
                guard.monitor.active = true;
            }
            Err(error) => {
                let stale = current != self.inner.borrow().monitor_generation;
                if stale {
                    return;
                }
                self.stop_monitor();
                self.inner.borrow_mut().monitor.error = error;
            }
        }
    }

    pub async fn toggle_monitor(&self) {
        let is_active = self.inner.borrow().monitor.active;
        if is_active {
            self.stop_monitor();
        } else {
            self.start_monitor().await;
        }
    }

    pub async fn record_or_stop(&self) {
        let is_recording = self.inner.borrow().state.phase == VoicePhase::Recording;
        if is_recording {
            self.voice.finish().await;
            return;
        }
        self.stop_monitor();
        let device = {
            let mut guard = self.inner.borrow_mut();
            guard.transcript.clear();
            guard.detail.clear();
            (!guard.device.is_empty()).then(|| guard.device.clone())
        };
        self.voice.start(device).await;
    }

    pub fn cancel(&self) {
        self.voice.cancel();
    }

    pub async fn retry(&self) {
        self.voice.retry().await;
    }

    pub fn set_device(&self, device: impl Into<String>) {
        let next = device.into();
        let changed = {
            let mut guard = self.inner.borrow_mut();
            if guard.device == next {
                false
            } else {
                guard.device = next;
                true
            }
        };
        if changed {
            self.stop_monitor();
            self.voice.cancel();
        }
    }

    pub fn cleanup(&self) {
        self.stop_monitor();
        self.voice.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ServerHttp, ServerHttpBase, ServerKey};
    use crate::schema::integration_id::IntegrationID;
    use crate::util::voice_input::{RecorderStartOptions, VoiceRecorderClient};
    use serde_json::json;

    #[derive(Default)]
    struct MockVoiceApiState {
        config: Vec<VoiceConfigEntry>,
        connections: Vec<SavedConnection>,
        models: Vec<VoiceModel>,
        load_error: Option<VoiceApiError>,
        connect_error: Option<VoiceApiError>,
        update_error: Option<VoiceApiError>,
        models_error: Option<VoiceApiError>,
        realtime_error: Option<VoiceApiError>,
        transcribe_result: Option<Result<String, VoiceApiError>>,
        updated_configs: Vec<VoiceSettingsData>,
        rotated_keys: Vec<(credential::ID, String)>,
        removed_keys: Vec<credential::ID>,
        next_connection_id: usize,
    }

    struct MockVoiceApi {
        state: Rc<RefCell<MockVoiceApiState>>,
    }

    impl MockVoiceApi {
        fn new(state: MockVoiceApiState) -> (Rc<Self>, Rc<RefCell<MockVoiceApiState>>) {
            let shared = Rc::new(RefCell::new(state));
            (Rc::new(Self { state: Rc::clone(&shared) }), shared)
        }
    }

    impl VoiceServerApi for MockVoiceApi {
        fn get_config(&self) -> BoxFuture<Result<Vec<VoiceConfigEntry>, VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let guard = st.borrow();
                if let Some(ref err) = guard.load_error {
                    return Err(err.clone());
                }
                Ok(guard.config.clone())
            })
        }

        fn update_voice_config(
            &self,
            voice: VoiceSettingsData,
        ) -> BoxFuture<Result<(), VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let mut guard = st.borrow_mut();
                if let Some(ref err) = guard.update_error {
                    return Err(err.clone());
                }
                guard.updated_configs.push(voice.clone());
                guard.config = vec![VoiceConfigEntry::Document { voice: Some(voice) }];
                Ok(())
            })
        }

        fn list_connections(&self) -> BoxFuture<Result<Vec<SavedConnection>, VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let guard = st.borrow();
                if let Some(ref err) = guard.load_error {
                    return Err(err.clone());
                }
                Ok(guard.connections.clone())
            })
        }

        fn connect(&self, input: ConnectInput) -> BoxFuture<Result<SavedConnection, VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let mut guard = st.borrow_mut();
                if let Some(ref err) = guard.connect_error {
                    return Err(err.clone());
                }
                guard.next_connection_id += 1;
                let entry = SavedConnection {
                    id: credential::ID(format!("cred_{}", guard.next_connection_id)),
                    label: input.label,
                    integration_id: IntegrationID::new(VOICE_INTEGRATION_ID),
                };
                guard.connections.push(entry.clone());
                Ok(entry)
            })
        }

        fn list_models(
            &self,
            _input: ModelsInput,
        ) -> BoxFuture<Result<Vec<VoiceModel>, VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let guard = st.borrow();
                if let Some(ref err) = guard.models_error {
                    return Err(err.clone());
                }
                Ok(guard.models.clone())
            })
        }

        fn update_credential(
            &self,
            credential_id: credential::ID,
            key: String,
        ) -> BoxFuture<Result<(), VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                st.borrow_mut().rotated_keys.push((credential_id, key));
                Ok(())
            })
        }

        fn remove_credential(
            &self,
            credential_id: credential::ID,
        ) -> BoxFuture<Result<(), VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let mut guard = st.borrow_mut();
                guard.removed_keys.push(credential_id.clone());
                guard.connections.retain(|c| c.id != credential_id);
                Ok(())
            })
        }

        fn realtime_access(&self) -> BoxFuture<Result<VoiceRealtimeAccess, VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                let guard = st.borrow();
                if let Some(ref err) = guard.realtime_error {
                    return Err(err.clone());
                }
                Ok(VoiceRealtimeAccess {
                    token: "rt_tok".to_owned(),
                    url: "wss://example.com/rt".to_owned(),
                    language: Some("en".to_owned()),
                })
            })
        }

        fn transcribe(
            &self,
            _audio_base64: String,
            _signal: AbortHandle,
        ) -> BoxFuture<Result<String, VoiceApiError>> {
            let st = Rc::clone(&self.state);
            Box::pin(async move {
                st.borrow()
                    .transcribe_result
                    .clone()
                    .unwrap_or_else(|| Ok("hello world".to_owned()))
            })
        }
    }

    struct StubRecorder;

    impl VoiceRecorderClient for StubRecorder {
        fn start(&mut self, _options: RecorderStartOptions) -> BoxFuture<Result<(), VoiceOpError>> {
            Box::pin(async { Ok(()) })
        }
        fn stop(&mut self) -> BoxFuture<Result<Vec<u8>, VoiceOpError>> {
            Box::pin(async { Ok(b"RIFFdemo".to_vec()) })
        }
        fn cancel(&mut self) {}
    }

    struct StubMonitorHandle {
        stopped: Rc<RefCell<bool>>,
    }

    impl VoiceMonitorHandle for StubMonitorHandle {
        fn stop(&mut self) {
            *self.stopped.borrow_mut() = true;
        }
    }

    struct StubMonitorHost {
        stopped: Rc<RefCell<bool>>,
        fail: Option<String>,
    }

    impl VoiceMonitorHost for StubMonitorHost {
        fn start(
            &self,
            _device: Option<String>,
            _on_level: MonitorLevelCallback,
        ) -> BoxFuture<Result<Box<dyn VoiceMonitorHandle>, String>> {
            let stopped = Rc::clone(&self.stopped);
            let fail = self.fail.clone();
            Box::pin(async move {
                if let Some(err) = fail {
                    return Err(err);
                }
                Ok(Box::new(StubMonitorHandle { stopped }) as Box<dyn VoiceMonitorHandle>)
            })
        }
    }

    fn http_server(url: &str, name: &str) -> SettingsServer {
        let conn = ServerConnectionAny::Http(ServerHttp {
            kind: "http".to_owned(),
            http: ServerHttpBase {
                url: url.to_owned(),
                password: None,
            },
            display_name: Some(name.to_owned()),
            label: None,
        });
        SettingsServer {
            key: ServerKey::make(url),
            name: name.to_owned(),
            connection: Some(conn),
            source: None,
        }
    }

    #[test]
    fn settings_voice_selects_server_by_chosen_preferred_source_or_singleton() {
        let s1 = http_server("http://127.0.0.1:4001", "Primary");
        let s2 = http_server("http://127.0.0.1:4002", "Remote");

        let mut single = SettingsVoice::new(vec![s1.clone()], None, None);
        assert!(!single.show_server_selector());
        assert_eq!(single.selected().unwrap().name, "Primary");

        let mut multi = SettingsVoice::new(
            vec![s1.clone(), s2.clone()],
            s1.connection.clone(),
            Some(s2.key.as_str().to_owned()),
        );
        assert!(multi.show_server_selector());
        assert_eq!(multi.selected().unwrap().name, "Remote");

        multi.set_chosen(Some(s1.key.as_str()));
        assert_eq!(multi.selected().unwrap().name, "Primary");

        // Empty string resets chosen back to None
        multi.set_chosen(Some(""));
        assert_eq!(multi.chosen(), None);
        assert_eq!(multi.selected().unwrap().name, "Remote");

        single.set_preferred(None);
        single.set_source(s2.connection.clone());
        assert!(single.selected().is_none());
    }

    #[tokio::test]
    async fn refreshes_microphones_filters_audioinput_and_tracks_missing_device() {
        let mut unavailable = VoiceSettingsController::default();
        unavailable.refresh_microphones().await;
        assert_eq!(unavailable.microphone().error, MSG_MICROPHONE_UNAVAILABLE);

        let enumerator: EnumerateDevicesFn =
            Rc::new(|| -> BoxFuture<Result<Vec<AudioInputDevice>, String>> {
                Box::pin(async {
                    Ok(vec![
                    AudioInputDevice {
                        device_id: "default".to_owned(),
                        label: "Default".to_owned(),
                        kind: "audioinput".to_owned(),
                    },
                    AudioInputDevice {
                        device_id: "mic-1".to_owned(),
                        label: "Studio Mic".to_owned(),
                        kind: "audioinput".to_owned(),
                    },
                    AudioInputDevice {
                        device_id: "mic-2".to_owned(),
                        label: String::new(),
                        kind: "audioinput".to_owned(),
                    },
                    AudioInputDevice {
                        device_id: "spk-1".to_owned(),
                        label: "Speakers".to_owned(),
                        kind: "audiooutput".to_owned(),
                    },
                ])
            })
        });

        let mut ctrl = VoiceSettingsController::new(None, Some(enumerator));
        ctrl.refresh_microphones().await;
        assert_eq!(ctrl.microphone().devices.len(), 3);
        assert!(!ctrl.microphone().is_empty());

        let options = ctrl.microphone().options("gone-mic");
        assert_eq!(options.len(), 4);
        assert_eq!(options[0].label, MSG_MICROPHONE_DEFAULT);
        assert!(options[1].missing);
        assert_eq!(options[1].value, "gone-mic");
        assert_eq!(options[2].label, "Studio Mic");
        assert_eq!(options[3].label, "Microphone 2");
    }

    #[tokio::test]
    async fn loads_saves_connects_discovers_models_and_validates_auto_save() {
        let (api, state) = MockVoiceApi::new(MockVoiceApiState {
            config: vec![VoiceConfigEntry::Document { voice: None }],
            connections: vec![],
            models: vec![
                VoiceModel {
                    id: "scribe_v2".to_owned(),
                    name: "Scribe v2".to_owned(),
                },
                VoiceModel {
                    id: "whisper-1".to_owned(),
                    name: "Whisper".to_owned(),
                },
            ],
            ..MockVoiceApiState::default()
        });

        let mut ctrl = VoiceSettingsController::new(Some(api as Rc<dyn VoiceServerApi>), None);
        let loaded = ctrl.load().await;
        assert!(loaded.is_some());
        assert!(!ctrl.configured());
        assert!(!ctrl.can_save()); // OpenAI requires a connection
        assert!(!ctrl.test_enabled());

        // Switching provider updates model defaults and clears connection
        ctrl.set_provider(VoiceProvider::Elevenlabs);
        assert_eq!(ctrl.form().model, "scribe_v2");
        ctrl.set_mode(VoiceMode::Realtime);
        ctrl.start_new_connection();
        assert_eq!(ctrl.form().connection, "new");
        assert_eq!(ctrl.form().label, "ElevenLabs");
        assert!(!ctrl.can_save()); // key missing
        assert!(!ctrl.can_discover_models()); // blocked when connection == "new"

        ctrl.set_key("  sk_live_123  ");
        assert!(ctrl.can_save());
        ctrl.save(false).await;

        assert!(ctrl.configured());
        assert_eq!(ctrl.form().connection, "cred_1");
        assert_eq!(ctrl.form().key, "");
        assert_eq!(ctrl.take_toasts(), vec![MSG_SETTINGS_SAVED.to_owned()]);
        assert!(ctrl.test_enabled());
        assert_eq!(ctrl.auto_save_status(), VoiceAutoSaveStatus::Saved);
        assert!(ctrl.has_managed_voice_keys());

        let saved_cfg = state.borrow().updated_configs.last().unwrap().clone();
        assert_eq!(saved_cfg.provider, VoiceProvider::Elevenlabs);
        assert_eq!(saved_cfg.mode, Some(VoiceMode::Realtime));

        // Editing language enables auto-save and disables test until saved
        ctrl.set_language("en");
        assert!(ctrl.should_auto_save());
        assert_eq!(ctrl.auto_save_status(), VoiceAutoSaveStatus::Pending);
        assert!(!ctrl.test_enabled());

        // Model discovery & search filtering
        assert!(ctrl.can_discover_models());
        ctrl.discover_models().await;
        assert_eq!(ctrl.model_status(), VoiceModelDiscoveryStatus::Loaded);
        ctrl.set_model_search("scribe");
        assert_eq!(ctrl.filtered_models().len(), 1);
        assert_eq!(ctrl.filtered_models()[0].id, "scribe_v2");

        // Cleanup flush saves automatically without toast
        ctrl.flush_on_cleanup().await;
        assert!(ctrl.take_toasts().is_empty());
        assert!(ctrl.test_enabled());

        // Switching baseURL invalidates discovered models
        ctrl.set_base_url("https://proxy.example.com");
        assert_eq!(ctrl.model_status(), VoiceModelDiscoveryStatus::Idle);
        assert!(ctrl.models().is_empty());
    }

    #[tokio::test]
    async fn handles_404_unsupported_and_key_rotation_and_removal() {
        let (api_404, _) = MockVoiceApi::new(MockVoiceApiState {
            load_error: Some(VoiceApiError::with_raw(
                "Not Found",
                json!({ "cause": { "status": 404 } }),
            )),
            ..MockVoiceApiState::default()
        });
        let mut ctrl_404 =
            VoiceSettingsController::new(Some(api_404 as Rc<dyn VoiceServerApi>), None);
        assert!(ctrl_404.load().await.is_none());
        assert_eq!(ctrl_404.form().load_error, Some(VoiceLoadError::Unsupported));

        let cred_id = credential::ID("cred_voice_1".to_owned());
        let (api, state) = MockVoiceApi::new(MockVoiceApiState {
            config: vec![VoiceConfigEntry::Document {
                voice: Some(VoiceSettingsData {
                    provider: VoiceProvider::Openai,
                    mode: None,
                    model: "gpt-4o-mini-transcribe".to_owned(),
                    connection: Some(ConnectionRef::Credential { id: cred_id.clone() }),
                    base_url: None,
                    language: None,
                }),
            }],
            connections: vec![SavedConnection {
                id: cred_id.clone(),
                label: "Voice".to_owned(),
                integration_id: IntegrationID::new(VOICE_INTEGRATION_ID),
            }],
            ..MockVoiceApiState::default()
        });

        let mut ctrl = VoiceSettingsController::new(Some(api as Rc<dyn VoiceServerApi>), None);
        ctrl.load().await;
        assert!(ctrl.configured());
        assert_eq!(ctrl.form().connection, "cred_voice_1");

        // Rotate key
        ctrl.begin_edit_key("cred_voice_1");
        ctrl.set_replacement_key("  new-secret  ");
        ctrl.rotate_key(cred_id.clone()).await;
        assert_eq!(ctrl.editing_key(), "");
        assert_eq!(ctrl.take_toasts(), vec![MSG_KEY_UPDATED.to_owned()]);
        assert_eq!(state.borrow().rotated_keys[0].1, "new-secret");

        // Remove active key clears config connection and sets configured=false
        ctrl.begin_remove_key("cred_voice_1");
        ctrl.remove_key(cred_id.clone()).await;
        assert!(!ctrl.configured());
        assert_eq!(ctrl.form().connection, "");
        assert_eq!(ctrl.removing_key(), "");
        assert_eq!(ctrl.take_toasts(), vec![MSG_KEY_REMOVED.to_owned()]);
        assert_eq!(state.borrow().removed_keys, vec![cred_id]);
        assert!(
            state
                .borrow()
                .updated_configs
                .last()
                .unwrap()
                .connection
                .is_none()
        );
    }

    #[tokio::test]
    async fn voice_settings_test_runs_monitor_and_transcription_lifecycle() {
        let (api, _) = MockVoiceApi::new(MockVoiceApiState {
            config: vec![VoiceConfigEntry::Document {
                voice: Some(VoiceSettingsData {
                    provider: VoiceProvider::Openai,
                    mode: None,
                    model: "gpt-4o-mini-transcribe".to_owned(),
                    connection: Some(ConnectionRef::Env(EnvInfo {
                        name: "OPENAI_API_KEY".to_owned(),
                    })),
                    base_url: None,
                    language: None,
                }),
            }],
            transcribe_result: Some(Ok("test transcript".to_owned())),
            ..MockVoiceApiState::default()
        });

        let monitor_stopped = Rc::new(RefCell::new(false));
        let accessed = Rc::new(RefCell::new(0usize));
        let accessed_cb = Rc::clone(&accessed);

        let test_ctrl = VoiceSettingsTestController::new(VoiceSettingsTestConfig {
            api: Some(api as Rc<dyn VoiceServerApi>),
            device: "mic-1".to_owned(),
            recorder: Box::new(|| Rc::new(RefCell::new(StubRecorder))),
            realtime: None,
            monitor_host: Some(Rc::new(StubMonitorHost {
                stopped: Rc::clone(&monitor_stopped),
                fail: None,
            }) as Rc<dyn VoiceMonitorHost>),
            request_microphone: Some(
                Rc::new(|| Box::pin(async { true }) as BoxFuture<bool>) as RequestMicrophoneFn,
            ),
            on_microphone_access: Some(
                Rc::new(move || *accessed_cb.borrow_mut() += 1) as OnMicrophoneAccessFn
            ),
        });

        test_ctrl.toggle_monitor().await;
        assert!(test_ctrl.monitor().active);
        assert_eq!(*accessed.borrow(), 1);
        test_ctrl.push_monitor_samples(&[0.25, -0.25, 0.25, -0.25]);
        assert!((test_ctrl.active_meter_level() - 1.0).abs() < 1e-6);

        // Starting recording stops monitor first
        test_ctrl.record_or_stop().await;
        assert!(!test_ctrl.monitor().active);
        assert!(*monitor_stopped.borrow());
        assert_eq!(test_ctrl.state().phase, VoicePhase::Recording);
        assert!(test_ctrl.busy());

        // Stopping recording transcribes and stores transcript
        test_ctrl.record_or_stop().await;
        assert_eq!(test_ctrl.state().phase, VoicePhase::Idle);
        assert_eq!(
            test_ctrl.effective_transcript().as_deref(),
            Some("test transcript")
        );
        assert_eq!(test_ctrl.effective_error(), None);
    }

    #[tokio::test]
    async fn voice_settings_test_surfaces_permission_denial_and_provider_errors() {
        let test_denied = VoiceSettingsTestController::new(VoiceSettingsTestConfig {
            api: None,
            device: String::new(),
            recorder: Box::new(|| Rc::new(RefCell::new(StubRecorder))),
            realtime: None,
            monitor_host: Some(Rc::new(StubMonitorHost {
                stopped: Rc::new(RefCell::new(false)),
                fail: None,
            }) as Rc<dyn VoiceMonitorHost>),
            request_microphone: Some(
                Rc::new(|| Box::pin(async { false }) as BoxFuture<bool>) as RequestMicrophoneFn,
            ),
            on_microphone_access: None,
        });

        test_denied.start_monitor().await;
        assert!(!test_denied.monitor().active);
        assert_eq!(test_denied.monitor().error, MSG_MICROPHONE_DENIED);

        let (api_fail, _) = MockVoiceApi::new(MockVoiceApiState {
            config: vec![VoiceConfigEntry::Document {
                voice: Some(VoiceSettingsData {
                    provider: VoiceProvider::Openai,
                    mode: None,
                    model: "gpt-4o-mini-transcribe".to_owned(),
                    connection: None,
                    base_url: Some("http://localhost:8000".to_owned()),
                    language: None,
                }),
            }],
            transcribe_result: Some(Err(VoiceApiError::new("invalid key"))),
            ..MockVoiceApiState::default()
        });

        let test_fail = VoiceSettingsTestController::new(VoiceSettingsTestConfig {
            api: Some(api_fail as Rc<dyn VoiceServerApi>),
            device: String::new(),
            recorder: Box::new(|| Rc::new(RefCell::new(StubRecorder))),
            realtime: None,
            monitor_host: None,
            request_microphone: None,
            on_microphone_access: None,
        });

        test_fail.record_or_stop().await;
        test_fail.record_or_stop().await;
        assert_eq!(test_fail.effective_error(), Some(VoiceError::Transcription));
        assert_eq!(
            test_fail.effective_error_detail().as_deref(),
            Some("invalid key")
        );
        assert_eq!(
            voice_error_message(VoiceError::Transcription),
            "Transcription failed. Check voice settings or retry."
        );
    }
}
