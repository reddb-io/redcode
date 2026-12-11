//! 1:1 port of `packages/gui-extensions/src/review/index.ts`.
//!
//! Extension manifest for the headless `review` GUI extension (English-only — Rule 8).

pub mod contract;
pub mod contributions;
pub mod kinds;
pub mod i18n;
pub mod model;

use crate::gui_extensions::file::contract::{file_tree_contract, open_in_app_contract};
use crate::gui_extensions::sdk::CodecFn;
use crate::gui_extensions::sdk::core::{
    Catalog, Definition, Extension, Store, StoreEntry, StoreFrom,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier matching `id: "review"` in `review/index.ts`.
pub const EXTENSION_ID: &str = "review";

/// Diff presentation style (`Schema.Literals(["unified", "split"])`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffStyle {
    Unified,
    #[default]
    Split,
}

/// Persisted diff style preference (`DiffState` in `review/index.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffState {
    pub diff_style: DiffStyle,
}

/// Review panel expand/collapse mode (`Schema.Literals(["expand", "collapse"])`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExpandMode {
    Expand,
    #[default]
    Collapse,
}

/// Persisted review panel expand preference (`PanelState` in `review/index.ts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPanelState {
    pub expand_mode: ExpandMode,
}

/// Persisted narrow-screen diff line-wrapping preference (`MobileDiff` in `review/index.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileDiff {
    pub wrap: bool,
}

/// Review change-source mode (`Schema.Literals(["git", "branch", "turn"])`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewSessionMode {
    Git,
    Branch,
    Turn,
}

/// Per-session persisted review state (`SessionState` in `review/index.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewSessionState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ReviewSessionMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub open: Vec<String>,
}

fn english_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Validates and normalizes `DiffState` (`{ diffStyle: "unified" | "split" }`).
pub fn diff_state_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: DiffState = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Validates and normalizes `ReviewPanelState` (`{ expandMode: "expand" | "collapse" }`).
pub fn panel_state_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: ReviewPanelState =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Validates and normalizes `MobileDiff` (`{ wrap: boolean }`).
pub fn mobile_diff_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: MobileDiff = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Validates and normalizes `ReviewSessionState` (`{ mode?, file?, open: string[] }`).
pub fn session_state_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let Some(obj) = value.as_object() else {
            return Err("expected object for review session store".to_owned());
        };
        if let Some(mode) = obj.get("mode")
            && !mode.is_string()
        {
            return Err("expected string literal for optional field 'mode'".to_owned());
        }
        if let Some(file) = obj.get("file")
            && !file.is_string()
        {
            return Err("expected string for optional field 'file'".to_owned());
        }
        let decoded: ReviewSessionState =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Legacy migration picker for `diff` from `"layout"` (`value?.review?.diffStyle`).
pub fn pick_diff_state(value: Option<&Value>) -> Option<Value> {
    let diff_style = value
        .and_then(Value::as_object)
        .and_then(|obj| obj.get("review"))
        .and_then(Value::as_object)
        .and_then(|review| review.get("diffStyle"))?;
    Some(json!({ "diffStyle": diff_style }))
}

/// Legacy migration picker for `panel` from `"review-panel-v2"` (`value?.expandMode`).
pub fn pick_panel_state(value: Option<&Value>) -> Option<Value> {
    let expand_mode = value
        .and_then(Value::as_object)
        .and_then(|obj| obj.get("expandMode"))?;
    Some(json!({ "expandMode": expand_mode }))
}

/// Legacy migration picker for `mobileDiff` from `"settings.v3"` (`value?.general?.mobileDiffWrap`).
pub fn pick_mobile_diff(value: Option<&Value>) -> Option<Value> {
    let wrap = value
        .and_then(Value::as_object)
        .and_then(|obj| obj.get("general"))
        .and_then(Value::as_object)
        .and_then(|general| general.get("mobileDiffWrap"))?;
    Some(json!({ "wrap": wrap }))
}

/// Legacy migration picker for `session` from `"layout"` (`sessions: "sessionView"`).
///
/// An entry that holds only other fields, such as its scroll, holds no review state.
pub fn pick_session_state(entry: Option<&Value>) -> Option<Value> {
    let obj = entry.and_then(Value::as_object)?;
    let mode = obj.get("reviewMode");
    let file = obj.get("reviewFile");
    let open = obj.get("reviewOpen");
    if mode.is_none() && file.is_none() && open.is_none() {
        return None;
    }

    let mut out = Map::new();
    if let Some(v) = mode {
        out.insert("mode".to_owned(), v.clone());
    }
    if let Some(v) = file {
        out.insert("file".to_owned(), v.clone());
    }
    if let Some(v) = open {
        out.insert("open".to_owned(), v.clone());
    }
    Some(Value::Object(out))
}

/// Builds and validates the `review` extension [`Definition`] (`export default Extension.define(...)`).
pub fn definition() -> Definition {
    let provides = BTreeMap::from([("changes".to_owned(), contract::changes_contract().into_token())]);

    // The changed files list in the file browser's tree; without it the list stays empty.
    // The toolbar also shows the file extension's "Open in" button.
    let uses = BTreeMap::from([
        ("tree".to_owned(), file_tree_contract().into_token()),
        ("openIn".to_owned(), open_in_app_contract().into_token()),
    ]);

    let mut stores = BTreeMap::new();
    stores.insert(
        "diff".to_owned(),
        StoreEntry::Window(Store::global(
            diff_state_codec(),
            json!({ "diffStyle": "split" }),
            vec![StoreFrom::Picked {
                key: "layout".to_owned(),
                sessions: None,
                pick: Arc::new(pick_diff_state),
            }],
        )),
    );
    stores.insert(
        "panel".to_owned(),
        StoreEntry::Window(Store::global(
            panel_state_codec(),
            json!({ "expandMode": "collapse" }),
            vec![StoreFrom::Picked {
                key: "review-panel-v2".to_owned(),
                sessions: None,
                pick: Arc::new(pick_panel_state),
            }],
        )),
    );
    // Whether narrow screens wrap long diff lines; stored before in the app settings.
    stores.insert(
        "mobileDiff".to_owned(),
        StoreEntry::Window(Store::global(
            mobile_diff_codec(),
            json!({ "wrap": true }),
            vec![StoreFrom::Picked {
                key: "settings.v3".to_owned(),
                sessions: None,
                pick: Arc::new(pick_mobile_diff),
            }],
        )),
    );
    // The mode, selected file and open files of each session.
    stores.insert(
        "session".to_owned(),
        StoreEntry::Window(Store::session(
            session_state_codec(),
            json!({ "open": [] }),
            vec![StoreFrom::Picked {
                key: "layout".to_owned(),
                sessions: Some("sessionView".to_owned()),
                pick: Arc::new(pick_session_state),
            }],
        )),
    );

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        provides,
        uses,
        stores,
        i18n: Some(english_catalog()),
        ..Default::default()
    })
    .expect("review extension definition is valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::context::window_store_keys;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn definition_declares_contracts_uses_stores_migrations_and_english_catalog() {
        let def = definition();
        assert_eq!(def.id, "review");
        assert!(!def.has_renderer);
        assert!(!def.has_main);

        assert_eq!(def.provides.len(), 1);
        assert_eq!(def.provides.get("changes").unwrap().id(), "review.changes");

        assert_eq!(def.uses.len(), 2);
        assert_eq!(def.uses.get("tree").unwrap().id(), "file.tree");
        assert_eq!(def.uses.get("openIn").unwrap().id(), "file.openInApp");
        assert!(def.requires.is_empty());

        assert_eq!(
            window_store_keys(&def),
            vec!["diff", "mobileDiff", "panel", "session"]
        );

        // diff store
        let StoreEntry::Window(diff_store) = def.stores.get("diff").expect("diff store") else {
            panic!("expected window store for diff");
        };
        assert_eq!(diff_store.scope, StoreScope::Global);
        assert_eq!(diff_store.initial, json!({ "diffStyle": "split" }));
        assert_eq!(
            (diff_store.schema)(json!({ "diffStyle": "unified" })).unwrap(),
            json!({ "diffStyle": "unified" })
        );
        assert!((diff_store.schema)(json!({ "diffStyle": "side" })).is_err());
        match &diff_store.from[0] {
            StoreFrom::Picked {
                key,
                sessions,
                pick,
            } => {
                assert_eq!(key, "layout");
                assert!(sessions.is_none());
                assert_eq!(pick(None), None);
                assert_eq!(pick(Some(&json!({ "review": {} }))), None);
                assert_eq!(
                    pick(Some(&json!({ "review": { "diffStyle": "unified" } }))),
                    Some(json!({ "diffStyle": "unified" }))
                );
            }
            StoreFrom::Key(_) => panic!("expected Picked migration for diff"),
        }

        // panel store
        let StoreEntry::Window(panel_store) = def.stores.get("panel").expect("panel store") else {
            panic!("expected window store for panel");
        };
        assert_eq!(panel_store.scope, StoreScope::Global);
        assert_eq!(panel_store.initial, json!({ "expandMode": "collapse" }));
        assert_eq!(
            (panel_store.schema)(json!({ "expandMode": "expand" })).unwrap(),
            json!({ "expandMode": "expand" })
        );
        assert!((panel_store.schema)(json!({ "expandMode": "auto" })).is_err());
        match &panel_store.from[0] {
            StoreFrom::Picked {
                key,
                sessions,
                pick,
            } => {
                assert_eq!(key, "review-panel-v2");
                assert!(sessions.is_none());
                assert_eq!(pick(Some(&json!({}))), None);
                assert_eq!(
                    pick(Some(&json!({ "expandMode": "expand" }))),
                    Some(json!({ "expandMode": "expand" }))
                );
            }
            StoreFrom::Key(_) => panic!("expected Picked migration for panel"),
        }

        // mobileDiff store
        let StoreEntry::Window(mobile_store) =
            def.stores.get("mobileDiff").expect("mobileDiff store")
        else {
            panic!("expected window store for mobileDiff");
        };
        assert_eq!(mobile_store.scope, StoreScope::Global);
        assert_eq!(mobile_store.initial, json!({ "wrap": true }));
        assert_eq!(
            (mobile_store.schema)(json!({ "wrap": false })).unwrap(),
            json!({ "wrap": false })
        );
        assert!((mobile_store.schema)(json!({ "wrap": "true" })).is_err());
        match &mobile_store.from[0] {
            StoreFrom::Picked {
                key,
                sessions,
                pick,
            } => {
                assert_eq!(key, "settings.v3");
                assert!(sessions.is_none());
                assert_eq!(pick(Some(&json!({ "general": {} }))), None);
                assert_eq!(
                    pick(Some(&json!({ "general": { "mobileDiffWrap": false } }))),
                    Some(json!({ "wrap": false }))
                );
            }
            StoreFrom::Key(_) => panic!("expected Picked migration for mobileDiff"),
        }

        // session store
        let StoreEntry::Window(session_store) =
            def.stores.get("session").expect("session store")
        else {
            panic!("expected window store for session");
        };
        assert_eq!(session_store.scope, StoreScope::Session);
        assert_eq!(session_store.initial, json!({ "open": [] }));
        assert_eq!(
            (session_store.schema)(json!({ "open": ["src/lib.rs"] })).unwrap(),
            json!({ "open": ["src/lib.rs"] })
        );
        assert_eq!(
            (session_store.schema)(json!({
                "mode": "branch",
                "file": "src/lib.rs",
                "open": ["src/lib.rs"]
            }))
            .unwrap(),
            json!({
                "mode": "branch",
                "file": "src/lib.rs",
                "open": ["src/lib.rs"]
            })
        );
        assert!((session_store.schema)(json!({ "mode": "unknown", "open": [] })).is_err());
        assert!((session_store.schema)(json!({ "mode": null, "open": [] })).is_err());
        assert!((session_store.schema)(json!({ "file": null, "open": [] })).is_err());
        assert!((session_store.schema)(json!({})).is_err());

        match &session_store.from[0] {
            StoreFrom::Picked {
                key,
                sessions,
                pick,
            } => {
                assert_eq!(key, "layout");
                assert_eq!(sessions.as_deref(), Some("sessionView"));
                // Non-review sessionView entries (e.g. scroll only) yield None.
                assert_eq!(pick(None), None);
                assert_eq!(pick(Some(&json!({ "scroll": { "top": 42 } }))), None);
                assert_eq!(
                    pick(Some(&json!({
                        "reviewMode": "turn",
                        "reviewFile": "README.md",
                        "reviewOpen": ["README.md"]
                    }))),
                    Some(json!({
                        "mode": "turn",
                        "file": "README.md",
                        "open": ["README.md"]
                    }))
                );
                assert_eq!(
                    pick(Some(&json!({ "reviewOpen": [] }))),
                    Some(json!({ "open": [] }))
                );
            }
            StoreFrom::Key(_) => panic!("expected Picked migration for session"),
        }

        let catalog = def.i18n.as_ref().expect("english catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("tab.title").map(String::as_str),
            Some("Review")
        );
        assert!(catalog.locales.is_empty());

        // Composes cleanly alongside the `file` extension (mutual `uses`).
        assert!(Extension::compose(vec![def, crate::gui_extensions::file::definition()]).is_ok());
    }
}
