//! 1:1 port of `packages/app/src/settings/model-data.ts`.

use crate::session_ui::timeline::detail::{
    TIMELINE_PRESETS, TimelineActivitySetting, TimelineCategory, TimelineDetail, TimelineExpansion,
    TimelinePlacement, TimelinePlacementSetting,
};
pub use crate::workspaces::paths::{WorkspaceDefaultDestination, WorkspaceLastUsed};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const MONO_DEFAULT: &str = "JetBrains Mono";
pub const SANS_DEFAULT: &str = "Space Grotesk";
pub const TERMINAL_DEFAULT: &str = "JetBrainsMono Nerd Font Mono";

const MONO_BASE: &str = "var(--reddb-font-family-mono)";
const SANS_BASE: &str = "var(--reddb-font-family-sans)";
const TERMINAL_BASE: &str = "\"JetBrainsMono Nerd Font Mono\", ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, \"Liberation Mono\", \"Courier New\", monospace";

fn font_input(font: Option<&str>) -> String {
    font.unwrap_or("").to_owned()
}

fn font_family(font: &str) -> String {
    if !font.is_empty()
        && font
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return font.to_owned();
    }
    let escaped = font.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{escaped}\"")
}

fn font_stack(font: Option<&str>, base: &str) -> String {
    let value = font.map(str::trim).unwrap_or("");
    if value.is_empty() {
        return base.to_owned();
    }
    format!("{}, {base}", font_family(value))
}

pub fn mono_input(font: Option<&str>) -> String {
    font_input(font)
}

pub fn sans_input(font: Option<&str>) -> String {
    font_input(font)
}

pub fn mono_font_family(font: Option<&str>) -> String {
    font_stack(font, MONO_BASE)
}

pub fn sans_font_family(font: Option<&str>) -> String {
    font_stack(font, SANS_BASE)
}

pub fn terminal_input(font: Option<&str>) -> String {
    font_input(font)
}

pub fn terminal_font_family(font: Option<&str>) -> String {
    font_stack(font, TERMINAL_BASE)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MobileTitlebarPosition {
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TerminalPlacement {
    Side,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FollowUpBehavior {
    Queue,
    Steer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelineWidth {
    Comfortable,
    Wide,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AppearanceDensity {
    Tiny,
    Compact,
    Comfortable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_save: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_notes: Option<bool>,
    pub show_file_tree: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_navigation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigation_labels: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigation_gap: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_search: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_terminal: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeline_width: Option<TimelineWidth>,
    pub timeline_detail: TimelineDetail,
    pub show_agent: bool,
    pub mobile_titlebar_position: MobileTitlebarPosition,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile_diff_wrap: Option<bool>,
    pub terminal_placement: TerminalPlacement,
    pub follow_up_behavior: FollowUpBehavior,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSettings {
    pub density: AppearanceDensity,
    pub font_size: f64,
    pub mono: String,
    pub sans: String,
    pub terminal: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummarySettings {
    pub project_expanded: bool,
    pub server_expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsSettings {
    pub auto_approve: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspacesSettings {
    pub default_destination: WorkspaceDefaultDestination,
    pub last_used: BTreeMap<String, WorkspaceLastUsed>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationSettings {
    pub agent: bool,
    pub permissions: bool,
    pub errors: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundSettings {
    pub agent_enabled: bool,
    pub agent: String,
    pub permissions_enabled: bool,
    pub permissions: String,
    pub errors_enabled: bool,
    pub errors: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice_device: Option<String>,
    pub general: GeneralSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_summary: Option<SessionSummarySettings>,
    pub appearance: AppearanceSettings,
    pub keybinds: BTreeMap<String, String>,
    pub permissions: PermissionsSettings,
    pub workspaces: WorkspacesSettings,
    pub notifications: NotificationSettings,
    pub sounds: SoundSettings,
}

pub fn default_settings() -> Settings {
    Settings {
        voice_device: None,
        general: GeneralSettings {
            auto_save: None,
            release_notes: None,
            show_file_tree: false,
            show_navigation: Some(true),
            navigation_labels: Some(true),
            navigation_gap: Some(12),
            show_search: None,
            show_terminal: None,
            timeline_width: None,
            timeline_detail: TIMELINE_PRESETS[1].value,
            show_agent: true,
            mobile_titlebar_position: MobileTitlebarPosition::Top,
            mobile_diff_wrap: None,
            terminal_placement: TerminalPlacement::Side,
            follow_up_behavior: FollowUpBehavior::Steer,
        },
        session_summary: None,
        appearance: AppearanceSettings {
            density: AppearanceDensity::Tiny,
            font_size: 14.0,
            mono: String::new(),
            sans: String::new(),
            terminal: String::new(),
        },
        keybinds: BTreeMap::new(),
        permissions: PermissionsSettings {
            auto_approve: false,
        },
        workspaces: WorkspacesSettings {
            default_destination: WorkspaceDefaultDestination::LastUsed,
            last_used: BTreeMap::new(),
        },
        notifications: NotificationSettings {
            agent: true,
            permissions: true,
            errors: false,
        },
        sounds: SoundSettings {
            agent_enabled: true,
            agent: "staplebops-01".to_owned(),
            permissions_enabled: true,
            permissions: "staplebops-02".to_owned(),
            errors_enabled: true,
            errors: "nope-03".to_owned(),
        },
    }
}

/// Strict schema decode/encode (fails on missing or invalid fields, matching `settingsSchema`).
pub fn settings_schema_decode(value: &Value) -> Result<Settings> {
    let settings: Settings = serde_json::from_value(value.clone())?;
    if !settings.appearance.font_size.is_finite() {
        bail!("appearance.fontSize must be finite");
    }
    if let Some(gap) = settings.general.navigation_gap
        && gap > 16
    {
        bail!("general.navigationGap must be between 0 and 16");
    }
    Ok(settings)
}

pub fn settings_schema_encode(settings: &Settings) -> Result<Value> {
    if !settings.appearance.font_size.is_finite() {
        bail!("appearance.fontSize must be finite");
    }
    if let Some(gap) = settings.general.navigation_gap
        && gap > 16
    {
        bail!("general.navigationGap must be between 0 and 16");
    }
    Ok(serde_json::to_value(settings)?)
}

fn legacy_timeline_activity(value: Option<&Value>) -> Option<TimelineActivitySetting> {
    let v = value?;
    if v.is_null() {
        return None;
    }
    if let Some(b) = v.as_bool() {
        return Some(TimelineActivitySetting {
            placement: if b {
                TimelinePlacement::Separate
            } else {
                TimelinePlacement::Grouped
            },
            details: if b {
                TimelineExpansion::Expanded
            } else {
                TimelineExpansion::Collapsed
            },
        });
    }
    match v.as_str()? {
        "hidden" => Some(TimelineActivitySetting {
            placement: TimelinePlacement::Hidden,
            details: TimelineExpansion::Collapsed,
        }),
        "compact" => Some(TimelineActivitySetting {
            placement: TimelinePlacement::Grouped,
            details: TimelineExpansion::Collapsed,
        }),
        "full" => Some(TimelineActivitySetting {
            placement: TimelinePlacement::Separate,
            details: TimelineExpansion::Expanded,
        }),
        _ => None,
    }
}

fn decode_placement(value: Option<&Value>) -> Option<TimelinePlacement> {
    match value?.as_str()? {
        "separate" => Some(TimelinePlacement::Separate),
        "grouped" => Some(TimelinePlacement::Grouped),
        "hidden" => Some(TimelinePlacement::Hidden),
        _ => None,
    }
}

fn decode_details(value: Option<&Value>) -> Option<TimelineExpansion> {
    match value?.as_str()? {
        "collapsed" => Some(TimelineExpansion::Collapsed),
        "expanded" => Some(TimelineExpansion::Expanded),
        _ => None,
    }
}

fn decode_stored_activity(
    value: Option<&Value>,
    category: TimelineCategory,
    fallback: TimelineActivitySetting,
) -> TimelineActivitySetting {
    let Some(v) = value else {
        return fallback;
    };
    if let Some(s) = v.as_str() {
        return match s {
            "expanded" => TimelineActivitySetting {
                placement: match category {
                    TimelineCategory::Subagents => TimelinePlacement::Separate,
                    TimelineCategory::Tools => TimelinePlacement::Grouped,
                    _ => TimelinePlacement::Separate,
                },
                details: TimelineExpansion::Expanded,
            },
            "collapsed" => TimelineActivitySetting {
                placement: match category {
                    TimelineCategory::Subagents => TimelinePlacement::Separate,
                    _ => TimelinePlacement::Grouped,
                },
                details: TimelineExpansion::Collapsed,
            },
            "hidden" => TimelineActivitySetting {
                placement: TimelinePlacement::Hidden,
                details: TimelineExpansion::Collapsed,
            },
            "visible" => TimelineActivitySetting {
                placement: match category {
                    TimelineCategory::Subagents => TimelinePlacement::Separate,
                    TimelineCategory::Tools => TimelinePlacement::Grouped,
                    _ => fallback.placement,
                },
                details: TimelineExpansion::Collapsed,
            },
            _ => fallback,
        };
    }
    let Some(obj) = v.as_object() else {
        return fallback;
    };
    TimelineActivitySetting {
        placement: decode_placement(obj.get("placement")).unwrap_or(fallback.placement),
        details: decode_details(obj.get("details")).unwrap_or(fallback.details),
    }
}

fn decode_stored_placement_only(
    value: Option<&Value>,
    category: TimelineCategory,
    fallback: TimelinePlacementSetting,
) -> TimelinePlacementSetting {
    let Some(v) = value else {
        return fallback;
    };
    if let Some(s) = v.as_str() {
        let placement = match s {
            "hidden" => TimelinePlacement::Hidden,
            "expanded" => match category {
                TimelineCategory::Tools => TimelinePlacement::Grouped,
                _ => TimelinePlacement::Separate,
            },
            "collapsed" => match category {
                TimelineCategory::Subagents => TimelinePlacement::Separate,
                _ => TimelinePlacement::Grouped,
            },
            "visible" => match category {
                TimelineCategory::Subagents => TimelinePlacement::Separate,
                TimelineCategory::Tools => TimelinePlacement::Grouped,
                _ => fallback.placement,
            },
            _ => fallback.placement,
        };
        return TimelinePlacementSetting { placement };
    }
    let Some(obj) = v.as_object() else {
        return fallback;
    };
    TimelinePlacementSetting {
        placement: decode_placement(obj.get("placement")).unwrap_or(fallback.placement),
    }
}

/// Lenient, migrating decoder mirroring `Persistence.withInitial(settingsPersistence, initial)`.
pub fn settings_persistence(value: &Value, initial: &Settings) -> Settings {
    let Some(root) = value.as_object() else {
        return initial.clone();
    };

    let voice_device = root
        .get("voiceDevice")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| initial.voice_device.clone());

    let general = match root.get("general").and_then(Value::as_object) {
        None => initial.general.clone(),
        Some(g) => {
            let init = &initial.general;
            let navigation_gap = match g.get("navigationGap").and_then(Value::as_i64) {
                Some(n) if (0..=16).contains(&n) => Some(n as u8),
                _ => init.navigation_gap,
            };

            let timeline_detail = match g.get("timelineDetail") {
                Some(td) => match td.as_object() {
                    Some(obj) => TimelineDetail {
                        shell: decode_stored_activity(
                            obj.get("shell"),
                            TimelineCategory::Shell,
                            init.timeline_detail.shell,
                        ),
                        edit: decode_stored_activity(
                            obj.get("edit"),
                            TimelineCategory::Edit,
                            init.timeline_detail.edit,
                        ),
                        thinking: decode_stored_activity(
                            obj.get("thinking"),
                            TimelineCategory::Thinking,
                            init.timeline_detail.thinking,
                        ),
                        subagents: decode_stored_placement_only(
                            obj.get("subagents"),
                            TimelineCategory::Subagents,
                            init.timeline_detail.subagents,
                        ),
                        notices: decode_stored_placement_only(
                            obj.get("notices"),
                            TimelineCategory::Notices,
                            init.timeline_detail.notices,
                        ),
                        tools: decode_stored_placement_only(
                            obj.get("tools"),
                            TimelineCategory::Tools,
                            init.timeline_detail.tools,
                        ),
                    },
                    None => init.timeline_detail,
                },
                None => {
                    // Migrate legacy switches; an explicit invalid reasoningMode decodes as null
                    // so it blocks fallback to showReasoningSummaries.
                    let thinking_source = match g.get("reasoningMode") {
                        Some(v) => {
                            if v.as_str()
                                .is_some_and(|s| matches!(s, "hidden" | "compact" | "full"))
                            {
                                Some(v)
                            } else {
                                None
                            }
                        }
                        None => g.get("showReasoningSummaries"),
                    };
                    TimelineDetail {
                        shell: legacy_timeline_activity(g.get("shellToolPartsExpanded"))
                            .unwrap_or(init.timeline_detail.shell),
                        edit: legacy_timeline_activity(g.get("editToolPartsExpanded"))
                            .unwrap_or(init.timeline_detail.edit),
                        thinking: legacy_timeline_activity(thinking_source)
                            .unwrap_or(init.timeline_detail.thinking),
                        subagents: init.timeline_detail.subagents,
                        notices: init.timeline_detail.notices,
                        tools: init.timeline_detail.tools,
                    }
                }
            };

            GeneralSettings {
                auto_save: g.get("autoSave").and_then(Value::as_bool).or(init.auto_save),
                release_notes: g
                    .get("releaseNotes")
                    .and_then(Value::as_bool)
                    .or(init.release_notes),
                show_file_tree: g
                    .get("showFileTree")
                    .and_then(Value::as_bool)
                    .unwrap_or(init.show_file_tree),
                show_navigation: g
                    .get("showNavigation")
                    .and_then(Value::as_bool)
                    .or(init.show_navigation),
                navigation_labels: g
                    .get("navigationLabels")
                    .and_then(Value::as_bool)
                    .or(init.navigation_labels),
                navigation_gap,
                show_search: g
                    .get("showSearch")
                    .and_then(Value::as_bool)
                    .or(init.show_search),
                show_terminal: g
                    .get("showTerminal")
                    .and_then(Value::as_bool)
                    .or(init.show_terminal),
                timeline_width: g
                    .get("timelineWidth")
                    .and_then(|v| serde_json::from_value::<TimelineWidth>(v.clone()).ok())
                    .or(init.timeline_width),
                timeline_detail,
                show_agent: g
                    .get("showAgent")
                    .and_then(Value::as_bool)
                    .unwrap_or(init.show_agent),
                mobile_titlebar_position: g
                    .get("mobileTitlebarPosition")
                    .and_then(|v| serde_json::from_value::<MobileTitlebarPosition>(v.clone()).ok())
                    .unwrap_or(init.mobile_titlebar_position),
                mobile_diff_wrap: g
                    .get("mobileDiffWrap")
                    .and_then(Value::as_bool)
                    .or(init.mobile_diff_wrap),
                terminal_placement: g
                    .get("terminalPlacement")
                    .and_then(|v| serde_json::from_value::<TerminalPlacement>(v.clone()).ok())
                    .unwrap_or(init.terminal_placement),
                follow_up_behavior: g
                    .get("followUpBehavior")
                    .and_then(|v| serde_json::from_value::<FollowUpBehavior>(v.clone()).ok())
                    .unwrap_or(init.follow_up_behavior),
            }
        }
    };

    let session_summary = root
        .get("sessionSummary")
        .and_then(Value::as_object)
        .map(|s| SessionSummarySettings {
            project_expanded: s
                .get("projectExpanded")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            server_expanded: s
                .get("serverExpanded")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
        .or_else(|| initial.session_summary.clone());

    let appearance = match root.get("appearance").and_then(Value::as_object) {
        None => initial.appearance.clone(),
        Some(a) => AppearanceSettings {
            density: a
                .get("density")
                .and_then(|v| serde_json::from_value::<AppearanceDensity>(v.clone()).ok())
                .unwrap_or(initial.appearance.density),
            font_size: a
                .get("fontSize")
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite())
                .unwrap_or(initial.appearance.font_size),
            mono: a
                .get("mono")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| initial.appearance.mono.clone()),
            sans: a
                .get("sans")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| initial.appearance.sans.clone()),
            terminal: a
                .get("terminal")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| initial.appearance.terminal.clone()),
        },
    };

    let keybinds = match root.get("keybinds").and_then(Value::as_object) {
        None => initial.keybinds.clone(),
        Some(k) => {
            let mut out = BTreeMap::new();
            for (key, val) in k {
                if let Some(s) = val.as_str() {
                    out.insert(key.clone(), s.to_owned());
                }
            }
            out
        }
    };

    let permissions = match root.get("permissions").and_then(Value::as_object) {
        None => initial.permissions.clone(),
        Some(p) => PermissionsSettings {
            auto_approve: p
                .get("autoApprove")
                .and_then(Value::as_bool)
                .unwrap_or(initial.permissions.auto_approve),
        },
    };

    let workspaces = match root.get("workspaces").and_then(Value::as_object) {
        None => initial.workspaces.clone(),
        Some(w) => {
            let default_destination = w
                .get("defaultDestination")
                .and_then(|v| serde_json::from_value::<WorkspaceDefaultDestination>(v.clone()).ok())
                .unwrap_or(initial.workspaces.default_destination);
            let last_used = match w.get("lastUsed").and_then(Value::as_object) {
                None => initial.workspaces.last_used.clone(),
                Some(lu) => {
                    let mut out = BTreeMap::new();
                    for (key, val) in lu {
                        if let Ok(parsed) = serde_json::from_value::<WorkspaceLastUsed>(val.clone()) {
                            out.insert(key.clone(), parsed);
                        }
                    }
                    out
                }
            };
            WorkspacesSettings {
                default_destination,
                last_used,
            }
        }
    };

    let notifications = match root.get("notifications").and_then(Value::as_object) {
        None => initial.notifications.clone(),
        Some(n) => NotificationSettings {
            agent: n
                .get("agent")
                .and_then(Value::as_bool)
                .unwrap_or(initial.notifications.agent),
            permissions: n
                .get("permissions")
                .and_then(Value::as_bool)
                .unwrap_or(initial.notifications.permissions),
            errors: n
                .get("errors")
                .and_then(Value::as_bool)
                .unwrap_or(initial.notifications.errors),
        },
    };

    let sounds = match root.get("sounds").and_then(Value::as_object) {
        None => initial.sounds.clone(),
        Some(s) => SoundSettings {
            agent_enabled: s
                .get("agentEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(initial.sounds.agent_enabled),
            agent: s
                .get("agent")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| initial.sounds.agent.clone()),
            permissions_enabled: s
                .get("permissionsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(initial.sounds.permissions_enabled),
            permissions: s
                .get("permissions")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| initial.sounds.permissions.clone()),
            errors_enabled: s
                .get("errorsEnabled")
                .and_then(Value::as_bool)
                .unwrap_or(initial.sounds.errors_enabled),
            errors: s
                .get("errors")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| initial.sounds.errors.clone()),
        },
    };

    Settings {
        voice_device,
        general,
        session_summary,
        appearance,
        keybinds,
        permissions,
        workspaces,
        notifications,
        sounds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
        let gen_obj = encoded["general"].as_object().unwrap();
        assert!(!gen_obj.contains_key("showStatus"));
        assert!(!gen_obj.contains_key("experimentalBrowser"));
        assert!(!gen_obj.contains_key("showProjectIcon"));
        assert!(!gen_obj.contains_key("showCustomAgents"));
        assert!(!encoded["appearance"].as_object().unwrap().contains_key("showProjectName"));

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
            settings_persistence(&json!({ "general": { "showReasoningSummaries": true } }), &initial)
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
    fn supplies_existing_defaults_for_empty_document() {
        assert_eq!(decode(json!({})), default_settings());
    }

    #[test]
    fn defaults_invalid_preferences_locally_while_retaining_valid_siblings() {
        let settings = decode(json!({
            "general": {
                "showTerminal": true,
                "autoSave": false,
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
            let mut expected = defaults.clone();
            expected.appearance.font_size = 18.0;
            assert_eq!(
                decode(json!({
                    "general": invalid,
                    "appearance": { "fontSize": 18 },
                    "keybinds": invalid,
                    "permissions": invalid,
                    "workspaces": invalid,
                    "notifications": invalid,
                    "sounds": invalid
                })),
                expected
            );
        }
    }

    #[test]
    fn does_not_silently_repair_invalid_values_during_strict_decode() {
        let mut raw = settings_schema_encode(&decode(json!({}))).unwrap();
        raw["appearance"]["fontSize"] = json!("large");
        assert!(settings_schema_decode(&raw).is_err());
    }

    #[test]
    fn settings_font_families_match_defaults_and_custom_stacks() {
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
}
