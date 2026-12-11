//! 1:1 port of `packages/gui-extensions/src/creator/index.ts`.

pub mod i18n;

use crate::gui_extensions::sdk::core::{
    Catalog, CodecFn, Definition, Extension, Store, StoreEntry,
};
use crate::schema::creator_plugin::Presentation;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier (`id: "creator"`).
pub const EXTENSION_ID: &str = "creator";

/// Stored global plugin presentation preferences (`stores.presentation` in `creator/index.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresentationStore {
    pub plugins: BTreeMap<String, Presentation>,
}

/// Allowed placement values for a foreground Creator panel (`Schema.Literals(["center", "workspace"])`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ForegroundPlacement {
    Center,
    Workspace,
}

/// Active foreground panel descriptor in `stores.foreground`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForegroundPanel {
    pub id: String,
    pub title: String,
    pub placement: ForegroundPlacement,
}

/// Stored per-session foreground panel state (`stores.foreground` in `creator/index.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForegroundStore {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel: Option<ForegroundPanel>,
}

fn presentation_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: PresentationStore =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

fn foreground_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: ForegroundStore =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Builds the English-only i18n catalog for the `creator` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `creator/index.ts`.
pub fn definition() -> Definition {
    let stores = BTreeMap::from([
        (
            "presentation".to_owned(),
            StoreEntry::Window(Store::global(
                presentation_codec(),
                json!({ "plugins": {} }),
                Vec::new(),
            )),
        ),
        (
            "foreground".to_owned(),
            StoreEntry::Window(Store::session(foreground_codec(), json!({}), Vec::new())),
        ),
    ]);

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(i18n_catalog()),
        stores,
        ..Definition::default()
    })
    .expect("creator extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn defines_creator_extension_manifest_and_validates_store_schemas() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "creator");
        assert!(def.legacy.is_empty());
        assert!(def.provides.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());

        match def
            .stores
            .get("presentation")
            .expect("presentation global store")
        {
            StoreEntry::Window(store) => {
                assert_eq!(store.scope, StoreScope::Global);
                assert_eq!(store.initial, json!({ "plugins": {} }));
                assert!(store.from.is_empty());

                let valid = json!({
                    "plugins": {
                        "demo": {
                            "shortcut": "both",
                            "icon": "grid-plus",
                            "color": "accent",
                            "placement": "right"
                        }
                    }
                });
                assert_eq!((store.schema)(valid.clone()).unwrap(), valid);
                assert!((store.schema)(json!({ "plugins": { "demo": { "placement": "invalid" } } })).is_err());
                assert!((store.schema)(json!({})).is_err());
            }
            other => panic!("expected global window store for presentation, got {other:?}"),
        }

        match def
            .stores
            .get("foreground")
            .expect("foreground session store")
        {
            StoreEntry::Window(store) => {
                assert_eq!(store.scope, StoreScope::Session);
                assert_eq!(store.initial, json!({}));
                assert!(store.from.is_empty());

                assert_eq!((store.schema)(json!({})).unwrap(), json!({}));
                let center = json!({
                    "panel": { "id": "p1", "title": "My Plugin", "placement": "center" }
                });
                assert_eq!((store.schema)(center.clone()).unwrap(), center);
                let workspace = json!({
                    "panel": { "id": "p2", "title": "Full View", "placement": "workspace" }
                });
                assert_eq!((store.schema)(workspace.clone()).unwrap(), workspace);

                // `"right"` is not a valid foreground placement literal.
                assert!(
                    (store.schema)(json!({
                        "panel": { "id": "p3", "title": "Side", "placement": "right" }
                    }))
                    .is_err()
                );
            }
            other => panic!("expected session window store for foreground, got {other:?}"),
        }

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("studio.tabs").map(String::as_str),
            Some("Creator workspace")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
