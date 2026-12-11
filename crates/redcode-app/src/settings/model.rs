//! 1:1 port of `packages/app/src/settings/model.tsx`.
//!
//! Headless settings store, context provider, and persistence bridge (Rule 6: no DOM/JSX).

use crate::runtime::persistence::storage::KvStorage;
use crate::runtime::server::scope::{ScopedKey, ServerScope};
use crate::session_ui::timeline::detail::TimelineDetail;
pub use crate::settings::model_data::{
    AppearanceDensity, AppearanceSettings, FollowUpBehavior, GeneralSettings, MONO_DEFAULT,
    MobileTitlebarPosition, NotificationSettings, PermissionsSettings, SANS_DEFAULT,
    SessionSummarySettings, Settings, SoundSettings, TERMINAL_DEFAULT, TerminalPlacement,
    TimelineWidth, WorkspaceDefaultDestination, WorkspaceLastUsed, WorkspacesSettings,
    default_settings, mono_font_family, mono_input, sans_font_family, sans_input,
    settings_persistence, settings_schema_decode, settings_schema_encode, terminal_font_family,
    terminal_input,
};
use crate::ui::context::helper::{SimpleContext, create_simple_context};
use anyhow::Result;
use serde_json::Value;
use std::sync::{Arc, Mutex};

pub const SETTINGS_CONTEXT_NAME: &str = "Settings";
pub const SETTINGS_STORAGE_KEY: &str = "settings.v3";

#[derive(Clone, Default)]
pub struct SettingsProviderProps {
    pub storage: Option<Arc<dyn KvStorage>>,
    pub initial: Option<Settings>,
}

fn load_initial_settings(
    storage: Option<&Arc<dyn KvStorage>>,
    initial: Option<Settings>,
) -> Settings {
    let base = initial.unwrap_or_else(default_settings);
    let Some(store) = storage else {
        return base;
    };
    let Ok(Some(raw)) = store.get_item(SETTINGS_STORAGE_KEY) else {
        return base;
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        let _ = store.remove_item(SETTINGS_STORAGE_KEY);
        return base;
    };
    let decoded = settings_persistence(&parsed, &base);
    if let Ok(encoded) = serde_json::to_string(&decoded)
        && encoded != raw
    {
        let _ = store.set_item(SETTINGS_STORAGE_KEY, &encoded);
    }
    decoded
}

fn persist_settings(storage: Option<&Arc<dyn KvStorage>>, settings: &Settings) {
    let Some(store) = storage else {
        return;
    };
    if let Ok(serialized) = serde_json::to_string(settings) {
        let _ = store.set_item(SETTINGS_STORAGE_KEY, &serialized);
    }
}

/// Headless settings controller matching the object returned by `useSettings()`.
#[derive(Clone)]
pub struct SettingsModel {
    store: Arc<Mutex<Settings>>,
    storage: Option<Arc<dyn KvStorage>>,
    ready: Arc<Mutex<bool>>,
}

impl SettingsModel {
    pub fn new(props: SettingsProviderProps) -> Self {
        let initial = load_initial_settings(props.storage.as_ref(), props.initial);
        Self {
            store: Arc::new(Mutex::new(initial)),
            storage: props.storage,
            ready: Arc::new(Mutex::new(true)),
        }
    }

    fn mutate(&self, updater: impl FnOnce(&mut Settings)) {
        let snapshot = {
            let mut guard = self.store.lock().unwrap();
            updater(&mut guard);
            guard.clone()
        };
        persist_settings(self.storage.as_ref(), &snapshot);
    }

    pub fn ready(&self) -> bool {
        *self.ready.lock().unwrap()
    }

    pub fn set_ready(&self, value: bool) {
        *self.ready.lock().unwrap() = value;
    }

    pub fn current(&self) -> Settings {
        self.store.lock().unwrap().clone()
    }

    pub fn voice(&self) -> SettingsVoice {
        SettingsVoice {
            model: self.clone(),
        }
    }

    pub fn general(&self) -> SettingsGeneral {
        SettingsGeneral {
            model: self.clone(),
        }
    }

    pub fn visibility(&self) -> SettingsVisibility {
        SettingsVisibility {
            model: self.clone(),
        }
    }

    pub fn appearance(&self) -> SettingsAppearance {
        SettingsAppearance {
            model: self.clone(),
        }
    }

    pub fn keybinds(&self) -> SettingsKeybinds {
        SettingsKeybinds {
            model: self.clone(),
        }
    }

    pub fn permissions(&self) -> SettingsPermissions {
        SettingsPermissions {
            model: self.clone(),
        }
    }

    pub fn workspaces(&self) -> SettingsWorkspaces {
        SettingsWorkspaces {
            model: self.clone(),
        }
    }

    pub fn notifications(&self) -> SettingsNotifications {
        SettingsNotifications {
            model: self.clone(),
        }
    }

    pub fn sounds(&self) -> SettingsSounds {
        SettingsSounds {
            model: self.clone(),
        }
    }

    /// Resolved `--font-family-mono` stack derived from current appearance settings.
    pub fn mono_font_stack(&self) -> String {
        let mono = self.store.lock().unwrap().appearance.mono.clone();
        mono_font_family(Some(&mono))
    }

    /// Resolved `--font-family-sans` stack derived from current appearance settings.
    pub fn sans_font_stack(&self) -> String {
        let sans = self.store.lock().unwrap().appearance.sans.clone();
        sans_font_family(Some(&sans))
    }
}

#[derive(Clone)]
pub struct SettingsVoice {
    model: SettingsModel,
}

impl SettingsVoice {
    pub fn device(&self) -> String {
        self.model
            .store
            .lock()
            .unwrap()
            .voice_device
            .clone()
            .unwrap_or_default()
    }

    pub fn set_device(&self, value: impl Into<String>) {
        let value = value.into();
        self.model.mutate(|s| {
            s.voice_device = Some(value);
        });
    }
}

#[derive(Clone)]
pub struct SettingsGeneral {
    model: SettingsModel,
}

impl SettingsGeneral {
    pub fn show_file_tree(&self) -> bool {
        self.model.store.lock().unwrap().general.show_file_tree
    }

    pub fn set_show_file_tree(&self, value: bool) {
        self.model.mutate(|s| {
            s.general.show_file_tree = value;
        });
    }

    pub fn show_navigation(&self) -> bool {
        self.model
            .store
            .lock()
            .unwrap()
            .general
            .show_navigation
            .unwrap_or_else(|| default_settings().general.show_navigation.unwrap_or(true))
    }

    pub fn set_show_navigation(&self, value: bool) {
        self.model.mutate(|s| {
            s.general.show_navigation = Some(value);
        });
    }

    pub fn navigation_gap(&self) -> u8 {
        self.model
            .store
            .lock()
            .unwrap()
            .general
            .navigation_gap
            .unwrap_or(12)
    }

    pub fn set_navigation_gap(&self, value: u8) {
        self.model.mutate(|s| {
            s.general.navigation_gap = Some(value);
        });
    }

    pub fn timeline_width(&self) -> TimelineWidth {
        self.model
            .store
            .lock()
            .unwrap()
            .general
            .timeline_width
            .unwrap_or(TimelineWidth::Wide)
    }

    pub fn set_timeline_width(&self, value: TimelineWidth) {
        self.model.mutate(|s| {
            s.general.timeline_width = Some(value);
        });
    }

    pub fn timeline_detail(&self) -> TimelineDetail {
        self.model.store.lock().unwrap().general.timeline_detail
    }

    pub fn set_timeline_detail(&self, value: TimelineDetail) {
        self.model.mutate(|s| {
            s.general.timeline_detail = value;
        });
    }

    pub fn show_agent(&self) -> bool {
        self.model.store.lock().unwrap().general.show_agent
    }

    pub fn set_show_agent(&self, value: bool) {
        self.model.mutate(|s| {
            s.general.show_agent = value;
        });
    }

    pub fn mobile_titlebar_position(&self) -> MobileTitlebarPosition {
        self.model
            .store
            .lock()
            .unwrap()
            .general
            .mobile_titlebar_position
    }

    pub fn set_mobile_titlebar_position(&self, value: MobileTitlebarPosition) {
        self.model.mutate(|s| {
            s.general.mobile_titlebar_position = value;
        });
    }

    pub fn terminal_placement(&self) -> TerminalPlacement {
        self.model.store.lock().unwrap().general.terminal_placement
    }

    pub fn set_terminal_placement(&self, value: TerminalPlacement) {
        self.model.mutate(|s| {
            s.general.terminal_placement = value;
        });
    }

    pub fn follow_up_behavior(&self) -> FollowUpBehavior {
        self.model.store.lock().unwrap().general.follow_up_behavior
    }

    pub fn set_follow_up_behavior(&self, value: FollowUpBehavior) {
        self.model.mutate(|s| {
            s.general.follow_up_behavior = value;
        });
    }
}

#[derive(Clone)]
pub struct SettingsVisibility {
    model: SettingsModel,
}

impl SettingsVisibility {
    pub fn file_tree(&self) -> bool {
        self.model.general().show_file_tree()
    }

    pub fn agent(&self) -> bool {
        self.model.general().show_agent()
    }
}

#[derive(Clone)]
pub struct SettingsAppearance {
    model: SettingsModel,
}

impl SettingsAppearance {
    pub fn density(&self) -> AppearanceDensity {
        self.model.store.lock().unwrap().appearance.density
    }

    pub fn set_density(&self, value: AppearanceDensity) {
        self.model.mutate(|s| {
            s.appearance.density = value;
        });
    }

    pub fn font_size(&self) -> f64 {
        self.model.store.lock().unwrap().appearance.font_size
    }

    pub fn set_font_size(&self, value: f64) {
        self.model.mutate(|s| {
            s.appearance.font_size = value;
        });
    }

    pub fn font(&self) -> String {
        self.model.store.lock().unwrap().appearance.mono.clone()
    }

    pub fn set_font(&self, value: &str) {
        let next = if value.trim().is_empty() {
            String::new()
        } else {
            value.to_owned()
        };
        self.model.mutate(|s| {
            s.appearance.mono = next;
        });
    }

    pub fn ui_font(&self) -> String {
        self.model.store.lock().unwrap().appearance.sans.clone()
    }

    pub fn set_ui_font(&self, value: &str) {
        let next = if value.trim().is_empty() {
            String::new()
        } else {
            value.to_owned()
        };
        self.model.mutate(|s| {
            s.appearance.sans = next;
        });
    }

    pub fn terminal_font(&self) -> String {
        self.model.store.lock().unwrap().appearance.terminal.clone()
    }

    pub fn set_terminal_font(&self, value: &str) {
        let next = if value.trim().is_empty() {
            String::new()
        } else {
            value.to_owned()
        };
        self.model.mutate(|s| {
            s.appearance.terminal = next;
        });
    }
}

#[derive(Clone)]
pub struct SettingsKeybinds {
    model: SettingsModel,
}

impl SettingsKeybinds {
    pub fn get(&self, action: &str) -> Option<String> {
        self.model.store.lock().unwrap().keybinds.get(action).cloned()
    }

    pub fn set(&self, action: impl Into<String>, keybind: impl Into<String>) {
        let action = action.into();
        let keybind = keybind.into();
        self.model.mutate(|s| {
            s.keybinds.insert(action, keybind);
        });
    }

    pub fn reset(&self, action: &str) {
        self.model.mutate(|s| {
            s.keybinds.remove(action);
        });
    }

    pub fn reset_all(&self) {
        self.model.mutate(|s| {
            s.keybinds.clear();
        });
    }
}

#[derive(Clone)]
pub struct SettingsPermissions {
    model: SettingsModel,
}

impl SettingsPermissions {
    pub fn auto_approve(&self) -> bool {
        self.model.store.lock().unwrap().permissions.auto_approve
    }

    pub fn set_auto_approve(&self, value: bool) {
        self.model.mutate(|s| {
            s.permissions.auto_approve = value;
        });
    }
}

#[derive(Clone)]
pub struct SettingsWorkspaces {
    model: SettingsModel,
}

impl SettingsWorkspaces {
    pub fn default_destination(&self) -> WorkspaceDefaultDestination {
        self.model
            .store
            .lock()
            .unwrap()
            .workspaces
            .default_destination
    }

    pub fn set_default_destination(&self, value: WorkspaceDefaultDestination) {
        self.model.mutate(|s| {
            s.workspaces.default_destination = value;
        });
    }

    pub fn last_used(&self, scope: &ServerScope, project_id: &str) -> Option<WorkspaceLastUsed> {
        let key = ScopedKey::from(scope, &[project_id]).ok()?;
        self.model
            .store
            .lock()
            .unwrap()
            .workspaces
            .last_used
            .get(key.as_str())
            .copied()
    }

    pub fn set_last_used(
        &self,
        scope: &ServerScope,
        project_id: &str,
        value: WorkspaceLastUsed,
    ) -> Result<()> {
        let key = ScopedKey::from(scope, &[project_id])?;
        self.model.mutate(|s| {
            s.workspaces.last_used.insert(key.as_str().to_owned(), value);
        });
        Ok(())
    }
}

#[derive(Clone)]
pub struct SettingsNotifications {
    model: SettingsModel,
}

impl SettingsNotifications {
    pub fn agent(&self) -> bool {
        self.model.store.lock().unwrap().notifications.agent
    }

    pub fn set_agent(&self, value: bool) {
        self.model.mutate(|s| {
            s.notifications.agent = value;
        });
    }

    pub fn permissions(&self) -> bool {
        self.model.store.lock().unwrap().notifications.permissions
    }

    pub fn set_permissions(&self, value: bool) {
        self.model.mutate(|s| {
            s.notifications.permissions = value;
        });
    }

    pub fn errors(&self) -> bool {
        self.model.store.lock().unwrap().notifications.errors
    }

    pub fn set_errors(&self, value: bool) {
        self.model.mutate(|s| {
            s.notifications.errors = value;
        });
    }
}

#[derive(Clone)]
pub struct SettingsSounds {
    model: SettingsModel,
}

impl SettingsSounds {
    pub fn agent_enabled(&self) -> bool {
        self.model.store.lock().unwrap().sounds.agent_enabled
    }

    pub fn set_agent_enabled(&self, value: bool) {
        self.model.mutate(|s| {
            s.sounds.agent_enabled = value;
        });
    }

    pub fn agent(&self) -> String {
        self.model.store.lock().unwrap().sounds.agent.clone()
    }

    pub fn set_agent(&self, value: impl Into<String>) {
        let value = value.into();
        self.model.mutate(|s| {
            s.sounds.agent = value;
        });
    }

    pub fn permissions_enabled(&self) -> bool {
        self.model.store.lock().unwrap().sounds.permissions_enabled
    }

    pub fn set_permissions_enabled(&self, value: bool) {
        self.model.mutate(|s| {
            s.sounds.permissions_enabled = value;
        });
    }

    pub fn permissions(&self) -> String {
        self.model.store.lock().unwrap().sounds.permissions.clone()
    }

    pub fn set_permissions(&self, value: impl Into<String>) {
        let value = value.into();
        self.model.mutate(|s| {
            s.sounds.permissions = value;
        });
    }

    pub fn errors_enabled(&self) -> bool {
        self.model.store.lock().unwrap().sounds.errors_enabled
    }

    pub fn set_errors_enabled(&self, value: bool) {
        self.model.mutate(|s| {
            s.sounds.errors_enabled = value;
        });
    }

    pub fn errors(&self) -> String {
        self.model.store.lock().unwrap().sounds.errors.clone()
    }

    pub fn set_errors(&self, value: impl Into<String>) {
        let value = value.into();
        self.model.mutate(|s| {
            s.sounds.errors = value;
        });
    }
}

/// Headless provider wrapper matching `SettingsProvider`.
#[derive(Clone)]
pub struct SettingsProvider {
    model: SettingsModel,
}

impl Default for SettingsProvider {
    fn default() -> Self {
        Self::new(SettingsProviderProps::default())
    }
}

impl SettingsProvider {
    pub fn new(props: SettingsProviderProps) -> Self {
        Self {
            model: create_settings_context().provide(props),
        }
    }

    pub fn model(&self) -> &SettingsModel {
        &self.model
    }
}

/// Builds the `SimpleContext` descriptor for `Settings` (`gate: false`).
pub fn create_settings_context() -> SimpleContext<SettingsModel, SettingsProviderProps> {
    create_simple_context(SETTINGS_CONTEXT_NAME, Some(false), SettingsModel::new)
}

/// Resolves the active settings model, mirroring `useSettings`.
pub fn use_settings(provider: Option<&SettingsProvider>) -> Result<&SettingsModel> {
    let ctx = create_settings_context();
    ctx.require(provider.map(SettingsProvider::model))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::persistence::storage::MemoryKvStorage;
    use crate::session_ui::timeline::detail::{
        TIMELINE_PRESETS, TimelineActivitySetting, TimelineExpansion, TimelinePlacement,
    };
    use serde_json::json;
    use std::collections::BTreeMap;

    fn decode(value: Value) -> Settings {
        settings_persistence(&value, &default_settings())
    }

    #[test]
    fn migrates_saved_switches_and_round_trips_current_settings() {
        let settings = decode(json!({
            "general": {
                "shellToolPartsExpanded": true,
                "editToolPartsExpanded": false,
                "showReasoningSummaries": true
            },
            "appearance": { "fontSize": 16 }
        }));

        assert_eq!(
            settings.general.timeline_detail,
            TimelineDetail {
                shell: TimelineActivitySetting {
                    placement: TimelinePlacement::Separate,
                    details: TimelineExpansion::Expanded,
                },
                edit: TimelineActivitySetting {
                    placement: TimelinePlacement::Grouped,
                    details: TimelineExpansion::Collapsed,
                },
                thinking: TimelineActivitySetting {
                    placement: TimelinePlacement::Separate,
                    details: TimelineExpansion::Expanded,
                },
                ..TIMELINE_PRESETS[1].value
            }
        );
        assert_eq!(settings.appearance.font_size, 16.0);
        let encoded = settings_schema_encode(&settings).unwrap();
        assert_eq!(decode(encoded), settings);
    }

    #[test]
    fn keeps_values_extensions_copy_out_once_and_discards_retired_preferences() {
        let settings = decode(json!({
            "general": {
                "showStatus": true,
                "showSearch": true,
                "experimentalBrowser": false,
                "showProjectIcon": true,
                "releaseNotes": false,
                "mobileDiffWrap": false,
                "showCustomAgents": false
            },
            "appearance": { "showProjectName": true },
            "sessionSummary": { "projectExpanded": false, "serverExpanded": true }
        }));

        assert_eq!(settings.general.show_search, Some(true));
        assert!(settings.general.show_agent);

        let encoded = settings_schema_encode(&settings).unwrap();
        let general_obj = encoded["general"].as_object().unwrap();
        assert!(!general_obj.contains_key("showStatus"));
        assert!(!general_obj.contains_key("experimentalBrowser"));
        assert!(!general_obj.contains_key("showProjectIcon"));
        assert!(!general_obj.contains_key("showCustomAgents"));
        assert!(
            !encoded["appearance"]
                .as_object()
                .unwrap()
                .contains_key("showProjectName")
        );

        let round_tripped = decode(encoded);
        assert_eq!(
            round_tripped.session_summary,
            Some(SessionSummarySettings {
                project_expanded: false,
                server_expanded: true,
            })
        );
        assert_eq!(round_tripped.general.release_notes, Some(false));
        assert_eq!(round_tripped.general.mobile_diff_wrap, Some(false));
    }

    #[test]
    fn uses_supplied_initial_values_independently_of_current_schema() {
        let mut initial = default_settings();
        initial.general.timeline_detail = TIMELINE_PRESETS[4].value;
        initial.general.auto_save = Some(false);
        initial.appearance.font_size = 20.0;

        assert_eq!(settings_persistence(&json!({}), &initial), initial);
        assert_eq!(
            settings_persistence(
                &json!({ "general": { "reasoningMode": "invalid", "showReasoningSummaries": true } }),
                &initial
            ),
            initial
        );
        assert_eq!(
            settings_persistence(
                &json!({ "general": { "showReasoningSummaries": true } }),
                &initial
            )
            .general
            .timeline_detail
            .thinking,
            TimelineActivitySetting {
                placement: TimelinePlacement::Separate,
                details: TimelineExpansion::Expanded,
            }
        );
        assert!(settings_schema_decode(&json!({})).is_err());
    }

    #[test]
    fn supplies_existing_defaults_for_an_empty_document() {
        assert_eq!(decode(json!({})), default_settings());
    }

    #[test]
    fn defaults_invalid_preferences_locally_while_retaining_valid_siblings() {
        let settings = decode(json!({
            "general": {
                "showTerminal": true,
                "autoSave": false,
                "releaseNotes": null,
                "reasoningMode": 3,
                "followUpBehavior": "invalid",
                "navigationGap": 17
            },
            "appearance": {
                "density": "invalid",
                "fontSize": "large",
                "mono": "Custom Mono",
                "tabLayout": "vertical",
                "showProjectName": true
            },
            "permissions": { "autoApprove": true },
            "workspaces": { "defaultDestination": "new", "lastUsed": { "good": "workspace", "bad": true } },
            "keybinds": { "good": "ctrl+k", "bad": 3 },
            "notifications": { "agent": false, "permissions": "yes", "errors": true },
            "sounds": { "agent": "custom", "agentEnabled": false, "permissions": 3 }
        }));

        assert_eq!(settings.general.show_terminal, Some(true));
        assert_eq!(settings.general.auto_save, Some(false));
        assert_eq!(settings.general.timeline_detail, TIMELINE_PRESETS[1].value);
        assert_eq!(settings.general.follow_up_behavior, FollowUpBehavior::Steer);
        assert_eq!(settings.general.navigation_gap, Some(12));
        assert_eq!(
            settings.appearance,
            AppearanceSettings {
                density: AppearanceDensity::Tiny,
                font_size: 14.0,
                mono: "Custom Mono".to_owned(),
                sans: String::new(),
                terminal: String::new(),
            }
        );
        assert!(settings.permissions.auto_approve);
        assert_eq!(
            settings.workspaces,
            WorkspacesSettings {
                default_destination: WorkspaceDefaultDestination::New,
                last_used: BTreeMap::from([("good".to_owned(), WorkspaceLastUsed::Workspace)]),
            }
        );
        assert_eq!(
            settings.keybinds,
            BTreeMap::from([("good".to_owned(), "ctrl+k".to_owned())])
        );
        assert_eq!(
            settings.notifications,
            NotificationSettings {
                agent: false,
                permissions: true,
                errors: true,
            }
        );
        assert_eq!(settings.sounds.agent, "custom");
        assert!(!settings.sounds.agent_enabled);
        assert_eq!(settings.sounds.permissions, "staplebops-02");
        let encoded = settings_schema_encode(&settings).unwrap();
        assert_eq!(decode(encoded), settings);
    }

    #[test]
    fn defaults_malformed_sections_without_losing_other_sections() {
        let defaults = decode(json!({}));
        for invalid in [
            Value::Null,
            json!(false),
            json!(7),
            json!("invalid"),
            json!([]),
        ] {
            let decoded = decode(json!({
                "general": invalid,
                "appearance": { "fontSize": 18 },
                "keybinds": invalid,
                "permissions": invalid,
                "workspaces": invalid,
                "notifications": invalid,
                "sounds": invalid,
            }));
            let mut expected = defaults.clone();
            expected.appearance.font_size = 18.0;
            assert_eq!(decoded, expected);
        }
    }

    #[test]
    fn does_not_silently_repair_invalid_values_during_encoding() {
        let mut encoded = settings_schema_encode(&decode(json!({}))).unwrap();
        encoded["appearance"] = json!({ "fontSize": "large" });
        assert!(settings_schema_decode(&encoded).is_err());

        let mut invalid = default_settings();
        invalid.appearance.font_size = f64::NAN;
        assert!(settings_schema_encode(&invalid).is_err());
    }

    #[test]
    fn settings_font_families_match_defaults_and_custom_precedence() {
        assert_eq!(SANS_DEFAULT, "Space Grotesk");
        assert!(sans_font_family(None).starts_with("var(--reddb-font-family-sans)"));
        assert!(sans_font_family(Some("")).starts_with("var(--reddb-font-family-sans)"));
        assert!(sans_font_family(Some("   ")).starts_with("var(--reddb-font-family-sans)"));
        assert!(
            sans_font_family(Some("Custom Sans"))
                .starts_with("\"Custom Sans\", var(--reddb-font-family-sans)")
        );

        assert_eq!(MONO_DEFAULT, "JetBrains Mono");
        assert!(mono_font_family(None).starts_with("var(--reddb-font-family-mono)"));
        assert!(mono_font_family(Some("")).starts_with("var(--reddb-font-family-mono)"));
        assert!(mono_font_family(Some("   ")).starts_with("var(--reddb-font-family-mono)"));
        assert!(
            mono_font_family(Some("Custom Mono"))
                .starts_with("\"Custom Mono\", var(--reddb-font-family-mono)")
        );

        assert!(
            terminal_font_family(None).starts_with("\"JetBrainsMono Nerd Font Mono\", ")
        );
    }

    #[test]
    fn settings_provider_and_controller_manage_all_sections_and_persistence() {
        let missing = use_settings(None).err().unwrap();
        assert_eq!(
            missing.to_string(),
            "Settings context must be used within a context provider"
        );
        assert!(!create_settings_context().gate());

        let storage = Arc::new(MemoryKvStorage::new());
        let provider = SettingsProvider::new(SettingsProviderProps {
            storage: Some(storage.clone()),
            initial: None,
        });
        let settings = use_settings(Some(&provider)).unwrap();
        assert!(settings.ready());

        // Voice
        assert_eq!(settings.voice().device(), "");
        settings.voice().set_device("mic-1");
        assert_eq!(settings.voice().device(), "mic-1");

        // General + visibility mirrors
        assert!(!settings.general().show_file_tree());
        settings.general().set_show_file_tree(true);
        assert!(settings.visibility().file_tree());

        settings.general().set_show_navigation(false);
        assert!(!settings.general().show_navigation());
        settings.general().set_navigation_gap(8);
        assert_eq!(settings.general().navigation_gap(), 8);
        assert_eq!(settings.general().timeline_width(), TimelineWidth::Wide);
        settings.general().set_timeline_width(TimelineWidth::Full);
        assert_eq!(settings.general().timeline_width(), TimelineWidth::Full);
        settings.general().set_timeline_detail(TIMELINE_PRESETS[0].value);
        assert_eq!(settings.general().timeline_detail(), TIMELINE_PRESETS[0].value);
        settings.general().set_show_agent(false);
        assert!(!settings.visibility().agent());
        settings
            .general()
            .set_mobile_titlebar_position(MobileTitlebarPosition::Bottom);
        assert_eq!(
            settings.general().mobile_titlebar_position(),
            MobileTitlebarPosition::Bottom
        );
        settings
            .general()
            .set_terminal_placement(TerminalPlacement::Bottom);
        assert_eq!(
            settings.general().terminal_placement(),
            TerminalPlacement::Bottom
        );
        settings
            .general()
            .set_follow_up_behavior(FollowUpBehavior::Queue);
        assert_eq!(
            settings.general().follow_up_behavior(),
            FollowUpBehavior::Queue
        );

        // Appearance: blank fonts normalize to empty string
        settings.appearance().set_density(AppearanceDensity::Compact);
        settings.appearance().set_font_size(15.0);
        settings.appearance().set_font("   ");
        assert_eq!(settings.appearance().font(), "");
        settings.appearance().set_font("Fira Code");
        assert_eq!(settings.appearance().font(), "Fira Code");
        assert!(settings.mono_font_stack().starts_with("\"Fira Code\", "));
        settings.appearance().set_ui_font("Inter");
        assert!(settings.sans_font_stack().starts_with("Inter, "));
        settings.appearance().set_terminal_font("   ");
        assert_eq!(settings.appearance().terminal_font(), "");

        // Keybinds
        settings.keybinds().set("search", "ctrl+k");
        settings.keybinds().set("save", "ctrl+s");
        assert_eq!(settings.keybinds().get("search").as_deref(), Some("ctrl+k"));
        settings.keybinds().reset("search");
        assert_eq!(settings.keybinds().get("search"), None);
        assert_eq!(settings.keybinds().get("save").as_deref(), Some("ctrl+s"));
        settings.keybinds().reset_all();
        assert_eq!(settings.keybinds().get("save"), None);

        // Permissions
        settings.permissions().set_auto_approve(true);
        assert!(settings.permissions().auto_approve());

        // Workspaces scoped keys
        let local = ServerScope::local();
        let remote = ServerScope::make("https://remote.example");
        settings
            .workspaces()
            .set_default_destination(WorkspaceDefaultDestination::New);
        assert_eq!(
            settings.workspaces().default_destination(),
            WorkspaceDefaultDestination::New
        );
        settings
            .workspaces()
            .set_last_used(&local, "proj-1", WorkspaceLastUsed::Workspace)
            .unwrap();
        settings
            .workspaces()
            .set_last_used(&remote, "proj-1", WorkspaceLastUsed::Local)
            .unwrap();
        assert_eq!(
            settings.workspaces().last_used(&local, "proj-1"),
            Some(WorkspaceLastUsed::Workspace)
        );
        assert_eq!(
            settings.workspaces().last_used(&remote, "proj-1"),
            Some(WorkspaceLastUsed::Local)
        );

        // Notifications & sounds
        settings.notifications().set_agent(false);
        settings.notifications().set_permissions(false);
        settings.notifications().set_errors(true);
        assert!(!settings.notifications().agent());
        assert!(!settings.notifications().permissions());
        assert!(settings.notifications().errors());

        settings.sounds().set_agent_enabled(false);
        settings.sounds().set_agent("ping");
        settings.sounds().set_permissions_enabled(false);
        settings.sounds().set_permissions("chime");
        settings.sounds().set_errors_enabled(false);
        settings.sounds().set_errors("buzz");
        assert!(!settings.sounds().agent_enabled());
        assert_eq!(settings.sounds().agent(), "ping");
        assert!(!settings.sounds().permissions_enabled());
        assert_eq!(settings.sounds().permissions(), "chime");
        assert!(!settings.sounds().errors_enabled());
        assert_eq!(settings.sounds().errors(), "buzz");

        // Rehydrating a fresh provider from storage preserves persisted values.
        let reloaded = SettingsProvider::new(SettingsProviderProps {
            storage: Some(storage),
            initial: None,
        });
        assert_eq!(reloaded.model().current(), settings.current());
    }
}
