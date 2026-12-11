//! 1:1 port of `packages/gui-extensions/src/file/index.ts`.
//!
//! Extension manifest for the headless `file` GUI extension (English-only — Rule 8).

pub mod artifact;
pub mod path;
pub mod resolve_link;
pub mod tree_model;
pub mod apps;
pub mod drag;
pub mod styles;
pub mod i18n;
pub mod context;
pub mod contract;

use crate::gui_extensions::browser::contract::browser_contract;
use crate::gui_extensions::review::contract::changes_contract;
use crate::gui_extensions::sdk::CodecFn;
use crate::gui_extensions::sdk::core::{
    Catalog, Definition, Extension, Store, StoreEntry, StoreFrom,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier matching `id: "file"` in `file/index.ts`.
pub const EXTENSION_ID: &str = "file";

/// Persisted file-tree tab preference matching `TreeState` in `file/index.ts`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TreeState {
    pub tab: context::TreeTab,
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

/// Validates and normalizes `TreeState` (`{ tab: "changes" | "all" }`).
pub fn tree_state_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: TreeState = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Validates and normalizes `OpenAppPreferences` (`{ app: OpenApp }`).
pub fn open_app_preferences_codec() -> CodecFn {
    Arc::new(|value: Value| {
        apps::OpenAppPreferences::decode(&value)
            .map(|prefs| prefs.encode())
            .map_err(|err| err.to_string())
    })
}

/// Legacy migration picker for the `tree` store from `"layout"` (`value?.fileTree?.tab`).
pub fn pick_tree_state(value: Option<&Value>) -> Option<Value> {
    let tab = value
        .and_then(Value::as_object)
        .and_then(|obj| obj.get("fileTree"))
        .and_then(Value::as_object)
        .and_then(|file_tree| file_tree.get("tab"))?;
    Some(json!({ "tab": tab }))
}

/// Builds and validates the `file` extension [`Definition`] (`export default Extension.define(...)`).
pub fn definition() -> Definition {
    let provides = BTreeMap::from([
        ("tree".to_owned(), contract::file_tree_contract().into_token()),
        (
            "openIn".to_owned(),
            contract::open_in_app_contract().into_token(),
        ),
    ]);

    // Without review the tree lists only the workspace files; without the browser, HTML opens as a file tab.
    let uses = BTreeMap::from([
        ("changes".to_owned(), changes_contract().into_token()),
        ("browser".to_owned(), browser_contract().into_token()),
    ]);

    let mut stores = BTreeMap::new();
    stores.insert(
        "tree".to_owned(),
        StoreEntry::Window(Store::global(
            tree_state_codec(),
            json!({ "tab": "changes" }),
            vec![StoreFrom::Picked {
                key: "layout".to_owned(),
                sessions: None,
                pick: Arc::new(pick_tree_state),
            }],
        )),
    );
    // The open-in-app choice. Only the desktop reads it.
    stores.insert(
        "app".to_owned(),
        StoreEntry::Window(Store::global(
            open_app_preferences_codec(),
            json!({ "app": "finder" }),
            vec![StoreFrom::Key("open.app".to_owned())],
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
    .expect("file extension definition is valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::context::window_store_keys;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn definition_declares_contracts_uses_stores_and_english_catalog() {
        let def = definition();
        assert_eq!(def.id, "file");
        assert!(!def.has_renderer);
        assert!(!def.has_main);

        assert_eq!(def.provides.len(), 2);
        assert_eq!(def.provides.get("tree").unwrap().id(), "file.tree");
        assert_eq!(def.provides.get("openIn").unwrap().id(), "file.openInApp");

        assert_eq!(def.uses.len(), 2);
        assert_eq!(def.uses.get("changes").unwrap().id(), "review.changes");
        assert_eq!(def.uses.get("browser").unwrap().id(), "browser");

        assert!(def.requires.is_empty());
        assert_eq!(window_store_keys(&def), vec!["app", "tree"]);

        let StoreEntry::Window(tree_store) = def.stores.get("tree").expect("tree store") else {
            panic!("expected window store for tree");
        };
        assert_eq!(tree_store.scope, StoreScope::Global);
        assert_eq!(tree_store.initial, json!({ "tab": "changes" }));
        assert_eq!(
            (tree_store.schema)(json!({ "tab": "all" })).unwrap(),
            json!({ "tab": "all" })
        );
        assert!((tree_store.schema)(json!({ "tab": "invalid" })).is_err());

        assert_eq!(tree_store.from.len(), 1);
        match &tree_store.from[0] {
            StoreFrom::Picked {
                key,
                sessions,
                pick,
            } => {
                assert_eq!(key, "layout");
                assert!(sessions.is_none());
                assert_eq!(pick(None), None);
                assert_eq!(pick(Some(&Value::Null)), None);
                assert_eq!(pick(Some(&json!({}))), None);
                assert_eq!(pick(Some(&json!({ "fileTree": {} }))), None);
                assert_eq!(
                    pick(Some(&json!({ "fileTree": { "tab": "all" } }))),
                    Some(json!({ "tab": "all" }))
                );
            }
            StoreFrom::Key(_) => panic!("expected Picked migration for tree store"),
        }

        let StoreEntry::Window(app_store) = def.stores.get("app").expect("app store") else {
            panic!("expected window store for app");
        };
        assert_eq!(app_store.scope, StoreScope::Global);
        assert_eq!(app_store.initial, json!({ "app": "finder" }));
        assert_eq!(
            (app_store.schema)(json!({ "app": "zed" })).unwrap(),
            json!({ "app": "zed" })
        );
        assert!((app_store.schema)(json!({ "app": "unknown" })).is_err());
        assert_eq!(app_store.from.len(), 1);
        match &app_store.from[0] {
            StoreFrom::Key(key) => assert_eq!(key, "open.app"),
            StoreFrom::Picked { .. } => panic!("expected Key migration for app store"),
        }

        let catalog = def.i18n.as_ref().expect("english catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("command.open").map(String::as_str),
            Some("Open file")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
