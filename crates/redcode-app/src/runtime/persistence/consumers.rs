//! 1:1 port of `packages/app/src/runtime/persistence/consumers.test.ts`.
//!
//! Persisted consumer schema codecs and comprehensive unit tests verifying default recovery,
//! lossy field/array/record handling, legacy migration precedence, and round-trip fidelity
//! across all persisted app consumers.

use crate::runtime::i18n::language::{LanguageStoreState, language_schema};
use crate::runtime::persistence::schema::{array, fallback, optional, record_optional, with_initial};
use crate::runtime::server::persistence::{IconState, ProjectMeta, ProjectState, VcsBranchInfo, VcsState};
use crate::schema::connection;
use crate::shell::notifications::notification::{Notification, NotificationStore};
use crate::workspaces::files::types::{FileViewState, SelectedLineRange};
use crate::workspaces::files::view_cache::FileViewsSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

const WORKSPACE_KEY: &str = "__workspace__";

/// Persisted `WorkspaceOnboardingSchema` (`new-session/view.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceOnboardingState {
    pub used: bool,
}

pub fn decode_workspace_onboarding(
    raw: &Value,
    initial: WorkspaceOnboardingState,
) -> WorkspaceOnboardingState {
    with_initial(raw, initial.clone(), |merged| {
        let used = fallback(
            merged.as_object().and_then(|o| o.get("used")),
            Value::as_bool,
            || initial.used,
        );
        Some(WorkspaceOnboardingState { used })
    })
}

/// Persisted `ProviderTipSchema` / `WorkspaceTipSchema` (`new-session/view.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TipDismissalState {
    pub dismissed_at: f64,
}

pub fn decode_finite_f64(value: Option<f64>, default: f64) -> f64 {
    value.filter(|n| n.is_finite()).unwrap_or(default)
}

pub fn decode_tip_dismissal(raw: &Value, initial: TipDismissalState) -> TipDismissalState {
    with_initial(raw, initial.clone(), |merged| {
        let dismissed_at = fallback(
            merged.as_object().and_then(|o| o.get("dismissedAt")),
            |v| v.as_f64().filter(|n| n.is_finite()),
            || initial.dismissed_at,
        );
        Some(TipDismissalState { dismissed_at })
    })
}

/// Persisted collapse map used by `HomeServersSchema` and `ModelProvidersSchema`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollapsedState {
    pub collapsed: BTreeMap<String, bool>,
}

pub fn decode_collapsed_state(raw: &Value, initial: CollapsedState) -> CollapsedState {
    with_initial(raw, initial, |merged| {
        let collapsed = match merged.as_object().and_then(|o| o.get("collapsed")) {
            Some(Value::Object(map)) => map
                .iter()
                .map(|(k, v)| (k.clone(), fallback(Some(v), Value::as_bool, || false)))
                .collect(),
            _ => BTreeMap::new(),
        };
        Some(CollapsedState { collapsed })
    })
}

/// Persisted `NotificationStore` codec (`shell/notifications/notification.tsx`).
pub fn decode_notification_store(raw: &Value, initial: NotificationStore) -> NotificationStore {
    with_initial(raw, initial, |merged| {
        let list = array(
            merged.as_object().and_then(|o| o.get("list")),
            |item| serde_json::from_value::<Notification>(item.clone()).ok(),
        );
        Some(NotificationStore { list })
    })
}

/// Persisted `VcsState` codec (`runtime/server/persistence.ts`).
pub fn decode_vcs_state(raw: &Value, initial: VcsState) -> VcsState {
    with_initial(raw, initial, |merged| {
        let value = optional(merged.as_object().and_then(|o| o.get("value")), |v| {
            serde_json::from_value::<VcsBranchInfo>(v.clone()).ok()
        });
        Some(VcsState { value })
    })
}

/// Persisted `ProjectState` codec (`runtime/server/persistence.ts`).
pub fn decode_project_state(raw: &Value, initial: ProjectState) -> ProjectState {
    with_initial(raw, initial, |merged| {
        let value = optional(merged.as_object().and_then(|o| o.get("value")), |v| {
            serde_json::from_value::<ProjectMeta>(v.clone()).ok()
        });
        Some(ProjectState { value })
    })
}

/// Persisted `IconState` codec (`runtime/server/persistence.ts`).
pub fn decode_icon_state(raw: &Value, initial: IconState) -> IconState {
    with_initial(raw, initial, |merged| {
        let value = optional(merged.as_object().and_then(|o| o.get("value")), |v| {
            v.as_str().map(str::to_owned)
        });
        Some(IconState { value })
    })
}

/// Persisted `ModelKey` (`providers/models/selection.tsx`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelKey {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

/// Persisted `ChoiceSchema` (`providers/models/selection.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelKey>,
    /// `None` = omitted/invalid, `Some(None)` = explicit `null`, `Some(Some(s))` = string variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<Option<String>>,
}

/// Persisted per-session `StateSchema` (`providers/models/selection.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionModelSelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choices: Option<BTreeMap<String, ModelChoice>>,
}

/// Persisted `ModelSelectionSchema` (`providers/models/selection.tsx`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelSelectionState {
    pub session: BTreeMap<String, SessionModelSelection>,
}

fn decode_optional_nullable_string(value: Option<&Value>) -> Option<Option<String>> {
    match value? {
        Value::Null => Some(None),
        Value::String(s) => Some(Some(s.clone())),
        _ => None,
    }
}

fn decode_model_choice(value: &Value) -> Option<ModelChoice> {
    let obj = value.as_object()?;
    let model = optional(obj.get("model"), |v| {
        serde_json::from_value::<ModelKey>(v.clone()).ok()
    });
    let variant = decode_optional_nullable_string(obj.get("variant"));
    Some(ModelChoice { model, variant })
}

fn decode_session_model_selection(value: &Value) -> Option<SessionModelSelection> {
    let obj = value.as_object()?;
    let choice = decode_model_choice(value)?;
    let agent = optional(obj.get("agent"), |v| v.as_str().map(str::to_owned));
    let choices = optional(obj.get("choices"), |v| {
        let map = v.as_object()?;
        let mut out = BTreeMap::new();
        for (k, entry) in map {
            out.insert(k.clone(), decode_model_choice(entry)?);
        }
        Some(out)
    });
    Some(SessionModelSelection {
        model: choice.model,
        variant: choice.variant,
        agent,
        choices,
    })
}

/// Decodes `ModelSelectionSchema` including legacy `pick` -> `session` migration.
pub fn decode_model_selection(
    raw: &Value,
    initial: ModelSelectionState,
) -> ModelSelectionState {
    let migrated = match raw.as_object() {
        Some(obj) => {
            let session_map = if let Some(Value::Object(current)) = obj.get("session") {
                current.clone()
            } else if let Some(Value::Object(pick)) = obj.get("pick") {
                pick.iter()
                    .filter(|(k, _)| k.as_str() != WORKSPACE_KEY)
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect::<Map<String, Value>>()
            } else {
                Map::new()
            };
            let mut next = Map::new();
            next.insert("session".to_owned(), Value::Object(session_map));
            Value::Object(next)
        }
        None => raw.clone(),
    };

    with_initial(&migrated, initial, |merged| {
        let session = record_optional(
            merged.as_object().and_then(|o| o.get("session")),
            decode_session_model_selection,
        );
        Some(ModelSelectionState { session })
    })
}

fn decode_file_view(value: &Value) -> FileViewState {
    let Some(obj) = value.as_object() else {
        return FileViewState::default();
    };
    let scroll_top = optional(obj.get("scrollTop"), |v| {
        v.as_f64().filter(|n| n.is_finite())
    });
    let scroll_left = optional(obj.get("scrollLeft"), |v| {
        v.as_f64().filter(|n| n.is_finite())
    });
    let selected_lines = match obj.get("selectedLines") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(other) => serde_json::from_value::<SelectedLineRange>(other.clone())
            .ok()
            .map(Some),
    };
    FileViewState {
        scroll_top,
        scroll_left,
        selected_lines,
    }
}

/// Decodes `FileViewsSchema` (`workspaces/files/view-cache.ts`).
pub fn decode_file_views(raw: &Value, initial: FileViewsSchema) -> FileViewsSchema {
    with_initial(raw, initial, |merged| {
        let file = match merged.as_object().and_then(|o| o.get("file")) {
            Some(Value::Object(map)) => map
                .iter()
                .map(|(k, v)| (k.clone(), decode_file_view(v)))
                .collect(),
            _ => BTreeMap::new(),
        };
        Some(FileViewsSchema { file })
    })
}

/// Decodes `languageSchema` (`runtime/i18n/language.tsx`).
pub fn decode_language(raw: &Value, initial_locale: &'static str) -> LanguageStoreState {
    language_schema(raw, initial_locale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::server::persistence::{ProjectCommandsMeta, ProjectIconMeta};
    use crate::schema::session_error;
    use crate::workspaces::files::types::LineSide;
    use serde_json::json;

    fn assert_roundtrip<T>(
        decode: impl Fn(&Value) -> T,
        cases: Vec<(Value, T)>,
    ) where
        T: Serialize + PartialEq + std::fmt::Debug,
    {
        for (input, expected) in cases {
            let value = decode(&input);
            assert_eq!(value, expected, "decode failed for input {input}");
            let encoded = serde_json::to_value(&value).unwrap();
            assert_eq!(
                decode(&encoded),
                value,
                "round-trip failed for encoded {encoded}"
            );
        }
    }

    #[test]
    fn workspace_onboarding_defaults_and_round_trips() {
        assert_roundtrip(
            |raw| decode_workspace_onboarding(raw, WorkspaceOnboardingState { used: false }),
            vec![
                (json!({}), WorkspaceOnboardingState { used: false }),
                (
                    json!({ "used": "true" }),
                    WorkspaceOnboardingState { used: false },
                ),
                (
                    json!({ "used": true }),
                    WorkspaceOnboardingState { used: true },
                ),
            ],
        );
    }

    #[test]
    fn provider_and_workspace_tips_default_invalid_or_non_finite_and_round_trip() {
        assert_roundtrip(
            |raw| decode_tip_dismissal(raw, TipDismissalState { dismissed_at: 0.0 }),
            vec![
                (json!({}), TipDismissalState { dismissed_at: 0.0 }),
                (
                    json!({ "dismissedAt": "yesterday" }),
                    TipDismissalState { dismissed_at: 0.0 },
                ),
                (
                    json!({ "dismissedAt": null }),
                    TipDismissalState { dismissed_at: 0.0 },
                ),
                (
                    json!({ "dismissedAt": 123 }),
                    TipDismissalState {
                        dismissed_at: 123.0,
                    },
                ),
            ],
        );
        // Non-finite numbers (Infinity / NaN) also fall back to initial 0.0.
        assert_eq!(decode_finite_f64(Some(f64::INFINITY), 0.0), 0.0);
        assert_eq!(decode_finite_f64(Some(f64::NEG_INFINITY), 0.0), 0.0);
        assert_eq!(decode_finite_f64(Some(f64::NAN), 0.0), 0.0);
        assert_eq!(decode_finite_f64(Some(123.0), 0.0), 123.0);
    }

    #[test]
    fn home_server_and_model_provider_collapse_default_and_round_trip() {
        let mut expected_mixed = BTreeMap::new();
        expected_mixed.insert("open".to_owned(), false);
        expected_mixed.insert("closed".to_owned(), true);
        expected_mixed.insert("invalid".to_owned(), false);

        assert_roundtrip(
            |raw| decode_collapsed_state(raw, CollapsedState::default()),
            vec![
                (json!({}), CollapsedState::default()),
                (json!({ "collapsed": [] }), CollapsedState::default()),
                (
                    json!({ "collapsed": { "open": false, "closed": true, "invalid": "false" } }),
                    CollapsedState {
                        collapsed: expected_mixed,
                    },
                ),
            ],
        );
    }

    #[test]
    fn notifications_drop_invalid_entries_and_round_trip_valid_ones() {
        let expected_list = vec![
            Notification::TurnComplete {
                directory: None,
                session: Some("session-1".to_owned()),
                metadata: None,
                time: 123.0,
                viewed: false,
            },
            Notification::Error {
                directory: None,
                session: None,
                metadata: None,
                time: 124.0,
                viewed: true,
                error: session_error::Error {
                    r#type: "api".to_owned(),
                    message: "failed".to_owned(),
                    status: Some(500),
                    response: None,
                    provider: None,
                    model: None,
                    url: None,
                },
            },
        ];

        assert_roundtrip(
            |raw| decode_notification_store(raw, NotificationStore { list: Vec::new() }),
            vec![
                (
                    json!({
                        "list": [
                            { "type": "turn-complete", "time": 123, "viewed": false, "session": "session-1" },
                            null,
                            { "type": "unknown", "time": 123, "viewed": false },
                            { "type": "error", "time": 124, "viewed": true, "error": "invalid" },
                            { "type": "error", "time": 124, "viewed": true, "error": { "type": "api", "message": "failed", "status": 500 } }
                        ]
                    }),
                    NotificationStore {
                        list: expected_list,
                    },
                ),
                (json!({}), NotificationStore { list: Vec::new() }),
                (
                    json!({ "list": {} }),
                    NotificationStore { list: Vec::new() },
                ),
            ],
        );
    }

    #[test]
    fn vcs_cache_defaults_invalid_strips_obsolete_and_round_trips() {
        assert_roundtrip(
            |raw| decode_vcs_state(raw, VcsState { value: None }),
            vec![
                (json!({}), VcsState { value: None }),
                (json!({ "value": null }), VcsState { value: None }),
                (
                    json!({ "value": { "branch": 1 } }),
                    VcsState { value: None },
                ),
                (
                    json!({ "value": { "default_branch": "main" } }),
                    VcsState {
                        value: Some(VcsBranchInfo {
                            branch: None,
                            default_branch: Some("main".to_owned()),
                        }),
                    },
                ),
                (
                    json!({ "value": { "branch": "feature", "default_branch": "main", "obsolete": true } }),
                    VcsState {
                        value: Some(VcsBranchInfo {
                            branch: Some("feature".to_owned()),
                            default_branch: Some("main".to_owned()),
                        }),
                    },
                ),
            ],
        );
    }

    #[test]
    fn project_cache_defaults_invalid_and_round_trips_valid_metadata() {
        assert_roundtrip(
            |raw| decode_project_state(raw, ProjectState { value: None }),
            vec![
                (json!({}), ProjectState { value: None }),
                (json!({ "value": [] }), ProjectState { value: None }),
                (
                    json!({ "value": { "icon": { "override": 1 } } }),
                    ProjectState { value: None },
                ),
                (
                    json!({ "value": { "commands": { "start": false } } }),
                    ProjectState { value: None },
                ),
                (
                    json!({ "value": {} }),
                    ProjectState {
                        value: Some(ProjectMeta::default()),
                    },
                ),
                (
                    json!({
                        "value": {
                            "name": "Project",
                            "icon": { "override": "data:image/png;base64,abc", "color": "blue" },
                            "commands": { "start": "bun dev" }
                        }
                    }),
                    ProjectState {
                        value: Some(ProjectMeta {
                            name: Some("Project".to_owned()),
                            icon: Some(ProjectIconMeta {
                                override_icon: Some("data:image/png;base64,abc".to_owned()),
                                color: Some("blue".to_owned()),
                            }),
                            commands: Some(ProjectCommandsMeta {
                                start: Some("bun dev".to_owned()),
                            }),
                        }),
                    },
                ),
            ],
        );
    }

    #[test]
    fn icon_cache_defaults_invalid_and_preserves_empty_string() {
        assert_roundtrip(
            |raw| decode_icon_state(raw, IconState { value: None }),
            vec![
                (json!({}), IconState { value: None }),
                (json!({ "value": 42 }), IconState { value: None }),
                (json!({ "value": null }), IconState { value: None }),
                (
                    json!({ "value": "" }),
                    IconState {
                        value: Some(String::new()),
                    },
                ),
                (
                    json!({ "value": "data:image/png;base64,abc" }),
                    IconState {
                        value: Some("data:image/png;base64,abc".to_owned()),
                    },
                ),
            ],
        );
    }

    #[test]
    fn current_model_selections_take_precedence_over_legacy_picks() {
        assert_eq!(
            decode_model_selection(&json!({}), ModelSelectionState::default()),
            ModelSelectionState::default()
        );
        assert_eq!(
            decode_model_selection(
                &json!({ "session": {}, "pick": { "session1": { "agent": "plan" } } }),
                ModelSelectionState::default()
            ),
            ModelSelectionState::default()
        );

        // When `session` is absent, legacy `pick` migrates while dropping `__workspace__`.
        let migrated = decode_model_selection(
            &json!({
                "pick": {
                    "session1": { "agent": "plan" },
                    "__workspace__": { "agent": "build" }
                }
            }),
            ModelSelectionState::default(),
        );
        assert_eq!(migrated.session.len(), 1);
        assert_eq!(
            migrated.session.get("session1").and_then(|s| s.agent.as_deref()),
            Some("plan")
        );
    }

    #[test]
    fn model_selection_validates_nested_model_keys_and_preserves_explicit_null_variants() {
        let state = decode_model_selection(
            &json!({
                "session": {
                    "good": {
                        "agent": "build",
                        "model": { "providerID": "provider", "modelID": "model", "variant": "high" },
                        "variant": null
                    },
                    "partial": {
                        "agent": "plan",
                        "model": { "providerID": "provider", "modelID": 42 },
                        "variant": false
                    },
                    "invalid": "build"
                }
            }),
            ModelSelectionState::default(),
        );

        assert_eq!(
            state.session.get("good"),
            Some(&SessionModelSelection {
                agent: Some("build".to_owned()),
                model: Some(ModelKey {
                    provider_id: "provider".to_owned(),
                    model_id: "model".to_owned(),
                    variant: Some("high".to_owned()),
                    connection: None,
                }),
                variant: Some(None),
                choices: None,
            })
        );
        let partial = state.session.get("partial").unwrap();
        assert_eq!(partial.agent.as_deref(), Some("plan"));
        assert!(partial.model.is_none());
        assert!(partial.variant.is_none());
        assert!(!state.session.contains_key("invalid"));
    }

    #[test]
    fn file_views_validate_scroll_positions_and_line_sides_independently() {
        assert_eq!(
            decode_file_views(&json!({}), FileViewsSchema::default()),
            FileViewsSchema::default()
        );

        let state = decode_file_views(
            &json!({
                "file": {
                    "good": {
                        "scrollTop": 12,
                        "scrollLeft": 4,
                        "selectedLines": { "start": 9, "end": 2, "side": "deletions", "endSide": "additions" }
                    },
                    "partial": {
                        "scrollTop": "12",
                        "scrollLeft": 8,
                        "selectedLines": { "start": 1, "end": 3, "side": "invalid" }
                    },
                    "cleared": { "selectedLines": null },
                    "invalid": false
                }
            }),
            FileViewsSchema::default(),
        );

        assert_eq!(
            state.file.get("good"),
            Some(&FileViewState {
                scroll_top: Some(12.0),
                scroll_left: Some(4.0),
                selected_lines: Some(Some(SelectedLineRange {
                    start: 9.0,
                    end: 2.0,
                    side: Some(LineSide::Deletions),
                    end_side: Some(LineSide::Additions),
                })),
            })
        );
        let partial = state.file.get("partial").unwrap();
        assert!(partial.scroll_top.is_none());
        assert_eq!(partial.scroll_left, Some(8.0));
        assert_eq!(
            partial.selected_lines,
            Some(Some(SelectedLineRange {
                start: 1.0,
                end: 3.0,
                side: None,
                end_side: None,
            }))
        );
        assert_eq!(state.file.get("cleared").unwrap().selected_lines, Some(None));
        assert_eq!(state.file.get("invalid"), Some(&FileViewState::default()));
    }

    #[test]
    fn language_preserves_runtime_defaults_and_normalizes_unsupported_locales_to_english() {
        assert_eq!(
            decode_language(&json!({}), "fr"),
            LanguageStoreState {
                locale: "fr".to_owned()
            }
        );
        assert_eq!(
            decode_language(&json!({ "locale": null }), "fr"),
            LanguageStoreState {
                locale: "fr".to_owned()
            }
        );
        assert_eq!(
            decode_language(&json!({ "locale": 42 }), "fr"),
            LanguageStoreState {
                locale: "fr".to_owned()
            }
        );
        assert_eq!(
            decode_language(&json!({ "locale": "unsupported" }), "fr"),
            LanguageStoreState {
                locale: "en".to_owned()
            }
        );
        assert_eq!(
            decode_language(&json!({ "locale": "ar" }), "fr"),
            LanguageStoreState {
                locale: "ar".to_owned()
            }
        );
    }
}
