//! 1:1 port of `packages/gui-extensions/src/updater/index.ts`.
//!
//! Extension manifest for the headless `updater` GUI extension (English-only — Rule 8).

pub mod release;
pub mod i18n;
pub mod actions;
pub mod contract;

use crate::gui_extensions::sdk::CodecFn;
use crate::gui_extensions::sdk::core::{
    Catalog, Definition, Extension, Store, StoreEntry, StoreFrom,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier matching `id: "updater"` in `updater/index.ts`.
pub const EXTENSION_ID: &str = "updater";

/// Main-process release cache store payload (`{ until: number, data?: string }`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReleaseCacheState {
    pub until: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

/// Global preference controlling post-update What's New popups (`ReleaseNotes` in `updater/index.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseNotesState {
    pub enabled: bool,
}

/// Last version whose What's New dialog was shown or skipped (`Seen` in `updater/index.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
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

/// Validates and normalizes `ReleaseCacheState` (`{ until: number, data?: string }`).
pub fn release_cache_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let Some(obj) = value.as_object() else {
            return Err("expected object for releaseCache store".to_owned());
        };
        let Some(until) = obj.get("until") else {
            return Err("missing required number field 'until'".to_owned());
        };
        if !until.is_number() {
            return Err("expected number for field 'until'".to_owned());
        }
        let mut out = Map::new();
        out.insert("until".to_owned(), until.clone());
        if let Some(data) = obj.get("data") {
            if !data.is_string() {
                return Err("expected string for optional field 'data'".to_owned());
            }
            out.insert("data".to_owned(), data.clone());
        }
        Ok(Value::Object(out))
    })
}

/// Validates and normalizes `ReleaseNotesState` (`{ enabled: boolean }`).
pub fn release_notes_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: ReleaseNotesState =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Validates and normalizes `SeenState` (`{ version?: string }`).
pub fn seen_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let Some(obj) = value.as_object() else {
            return Err("expected object for seen store".to_owned());
        };
        if let Some(version) = obj.get("version")
            && !version.is_string()
        {
            return Err("expected string for optional field 'version'".to_owned());
        }
        let decoded: SeenState = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Legacy migration picker for `releaseNotes` from `"settings.v3"` (`value?.general?.releaseNotes`).
pub fn pick_release_notes(value: Option<&Value>) -> Option<Value> {
    let enabled = value
        .and_then(Value::as_object)
        .and_then(|obj| obj.get("general"))
        .and_then(Value::as_object)
        .and_then(|general| general.get("releaseNotes"))?;
    Some(json!({ "enabled": enabled }))
}

/// Builds and validates the `updater` extension [`Definition`] (`export default Extension.define(...)`).
pub fn definition() -> Definition {
    let provides = BTreeMap::from([("updater".to_owned(), contract::Updater::ipc().into_token())]);

    let mut stores = BTreeMap::new();
    stores.insert(
        "releaseCache".to_owned(),
        StoreEntry::Main(Store::main(
            release_cache_codec(),
            json!({ "until": 0 }),
            Vec::new(),
        )),
    );
    // Whether What's New shows after an update; stored before in the app settings.
    stores.insert(
        "releaseNotes".to_owned(),
        StoreEntry::Window(Store::global(
            release_notes_codec(),
            json!({ "enabled": true }),
            vec![StoreFrom::Picked {
                key: "settings.v3".to_owned(),
                sessions: None,
                pick: Arc::new(pick_release_notes),
            }],
        )),
    );
    // The version whose What's New was last shown or skipped; stored before under the app's own key.
    stores.insert(
        "seen".to_owned(),
        StoreEntry::Window(Store::global(
            seen_codec(),
            json!({}),
            vec![StoreFrom::Key("highlights.v1".to_owned())],
        )),
    );

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        provides,
        stores,
        i18n: Some(english_catalog()),
        ..Default::default()
    })
    .expect("updater extension definition is valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::context::window_store_keys;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn definition_declares_ipc_provider_stores_migrations_and_english_catalog() {
        let def = definition();
        assert_eq!(def.id, "updater");
        assert!(!def.has_renderer);
        assert!(!def.has_main);

        assert_eq!(def.provides.len(), 1);
        let updater_token = def.provides.get("updater").expect("updater IPC token");
        assert!(updater_token.is_ipc());
        assert_eq!(updater_token.id(), "updater");
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());

        // Window store keys omit `Store.main` (`releaseCache`).
        assert_eq!(window_store_keys(&def), vec!["releaseNotes", "seen"]);

        let StoreEntry::Main(cache) = def.stores.get("releaseCache").expect("releaseCache store")
        else {
            panic!("expected main store for releaseCache");
        };
        assert_eq!(cache.scope, "main");
        assert_eq!(cache.initial, json!({ "until": 0 }));
        assert!(cache.from.is_empty());
        assert_eq!(
            (cache.schema)(json!({ "until": 0 })).unwrap(),
            json!({ "until": 0 })
        );
        assert_eq!(
            (cache.schema)(json!({ "until": 12345, "data": "[]" })).unwrap(),
            json!({ "until": 12345, "data": "[]" })
        );
        assert!((cache.schema)(json!({ "until": "now" })).is_err());
        assert!((cache.schema)(json!({ "until": 0, "data": null })).is_err());

        let StoreEntry::Window(notes) =
            def.stores.get("releaseNotes").expect("releaseNotes store")
        else {
            panic!("expected window store for releaseNotes");
        };
        assert_eq!(notes.scope, StoreScope::Global);
        assert_eq!(notes.initial, json!({ "enabled": true }));
        assert_eq!(
            (notes.schema)(json!({ "enabled": false })).unwrap(),
            json!({ "enabled": false })
        );
        assert!((notes.schema)(json!({ "enabled": "yes" })).is_err());
        match &notes.from[0] {
            StoreFrom::Picked {
                key,
                sessions,
                pick,
            } => {
                assert_eq!(key, "settings.v3");
                assert!(sessions.is_none());
                assert_eq!(pick(None), None);
                assert_eq!(pick(Some(&Value::Null)), None);
                assert_eq!(pick(Some(&json!({ "general": {} }))), None);
                assert_eq!(
                    pick(Some(&json!({ "general": { "releaseNotes": false } }))),
                    Some(json!({ "enabled": false }))
                );
            }
            StoreFrom::Key(_) => panic!("expected Picked migration for releaseNotes"),
        }

        let StoreEntry::Window(seen) = def.stores.get("seen").expect("seen store") else {
            panic!("expected window store for seen");
        };
        assert_eq!(seen.scope, StoreScope::Global);
        assert_eq!(seen.initial, json!({}));
        assert_eq!((seen.schema)(json!({})).unwrap(), json!({}));
        assert_eq!(
            (seen.schema)(json!({ "version": "2.0.18" })).unwrap(),
            json!({ "version": "2.0.18" })
        );
        assert!((seen.schema)(json!({ "version": null })).is_err());
        assert!((seen.schema)(json!({ "version": 2 })).is_err());
        match &seen.from[0] {
            StoreFrom::Key(key) => assert_eq!(key, "highlights.v1"),
            StoreFrom::Picked { .. } => panic!("expected Key migration for seen"),
        }

        let catalog = def.i18n.as_ref().expect("english catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("section.title").map(String::as_str),
            Some("Updates")
        );
        assert!(catalog.locales.is_empty());

        // Renderer + Main IPC verification check passes when main attaches `has_main = true`.
        let mut main_def = def.clone();
        main_def.has_main = true;
        assert!(Extension::ipcs_provided(std::slice::from_ref(&def), &[main_def]).is_ok());
        assert!(Extension::compose(vec![def]).is_ok());
    }
}
