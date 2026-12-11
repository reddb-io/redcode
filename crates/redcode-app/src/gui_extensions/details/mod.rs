//! 1:1 port of `packages/gui-extensions/src/details/index.ts`.

pub mod configured_lsp;
pub mod paths;
pub mod i18n;

use crate::gui_extensions::review::contract::changes_contract;
use crate::gui_extensions::sdk::core::{
    Catalog, CodecFn, Definition, Extension, Store, StoreEntry, StoreFrom,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier (`id: "details"`).
pub const EXTENSION_ID: &str = "details";

/// Legacy extension ids migrated onto `details` (`legacy: ["summary"]`).
pub const LEGACY_IDS: &[&str] = &["summary"];

/// Stored preferences schema (`Prefs` in `details/index.ts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsPrefs {
    pub project_expanded: bool,
    pub server_expanded: bool,
}

impl Default for DetailsPrefs {
    fn default() -> Self {
        Self {
            project_expanded: true,
            server_expanded: true,
        }
    }
}

/// Legacy `settings.v3` store migration picker (`value => value?.sessionSummary`).
pub fn pick_legacy_session_summary(value: Option<&Value>) -> Option<Value> {
    value
        .and_then(Value::as_object)
        .and_then(|obj| obj.get("sessionSummary"))
        .cloned()
}

fn prefs_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: DetailsPrefs =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Builds the English-only i18n catalog for the `details` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `details/index.ts`.
pub fn definition() -> Definition {
    let uses = BTreeMap::from([("changes".to_owned(), changes_contract().into_token())]);

    let stores = BTreeMap::from([(
        "prefs".to_owned(),
        StoreEntry::Window(Store::global(
            prefs_codec(),
            json!({ "projectExpanded": true, "serverExpanded": true }),
            vec![
                StoreFrom::Key("extension.summary.prefs".to_owned()),
                StoreFrom::Picked {
                    key: "settings.v3".to_owned(),
                    sessions: None,
                    pick: Arc::new(pick_legacy_session_summary),
                },
            ],
        )),
    )]);

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        legacy: LEGACY_IDS.iter().map(|&id| id.to_owned()).collect(),
        i18n: Some(i18n_catalog()),
        uses,
        stores,
        ..Definition::default()
    })
    .expect("details extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::review::contract::CHANGES_CONTRACT_ID;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn defines_details_extension_manifest_legacy_migrations_and_prefs() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "details");
        assert_eq!(def.legacy, vec!["summary".to_owned()]);
        assert!(def.provides.is_empty());
        assert!(def.requires.is_empty());

        let changes = def.uses.get("changes").expect("changes dependency");
        assert_eq!(changes.kind(), "contract");
        assert_eq!(changes.id(), CHANGES_CONTRACT_ID);

        match def.stores.get("prefs").expect("prefs global store") {
            StoreEntry::Window(store) => {
                assert_eq!(store.scope, StoreScope::Global);
                assert_eq!(
                    store.initial,
                    json!({ "projectExpanded": true, "serverExpanded": true })
                );
                assert_eq!(
                    (store.schema)(json!({ "projectExpanded": false, "serverExpanded": true }))
                        .unwrap(),
                    json!({ "projectExpanded": false, "serverExpanded": true })
                );
                assert!((store.schema)(json!({ "projectExpanded": true })).is_err());

                assert_eq!(store.from.len(), 2);
                match &store.from[0] {
                    StoreFrom::Key(key) => assert_eq!(key, "extension.summary.prefs"),
                    other => panic!("expected legacy key migration, got {other:?}"),
                }
                match &store.from[1] {
                    StoreFrom::Picked {
                        key,
                        sessions,
                        pick,
                    } => {
                        assert_eq!(key, "settings.v3");
                        assert!(sessions.is_none());
                        assert_eq!(pick(None), None);
                        assert_eq!(pick(Some(&Value::Null)), None);
                        assert_eq!(pick(Some(&json!({}))), None);
                        let migrated = json!({ "projectExpanded": false, "serverExpanded": false });
                        assert_eq!(
                            pick(Some(&json!({ "sessionSummary": migrated.clone() }))),
                            Some(migrated)
                        );
                    }
                    other => panic!("expected settings.v3 picked migration, got {other:?}"),
                }
            }
            other => panic!("expected global window store for prefs, got {other:?}"),
        }

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("title").map(String::as_str),
            Some("Session details")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
