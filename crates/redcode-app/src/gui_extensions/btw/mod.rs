//! 1:1 port of `packages/gui-extensions/src/btw/index.ts`.
//!
//! Extension manifest for the headless `btw` GUI extension (English-only — Rule 8).

pub mod i18n;
pub mod model;

use crate::gui_extensions::sdk::CodecFn;
use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension, Store, StoreEntry};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier matching `id: "btw"` in `btw/index.ts`.
pub const EXTENSION_ID: &str = "btw";

fn english_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Validates and normalizes persisted `/btw` session chat state (`Chats` schema in `btw/index.ts`).
pub fn chats_codec() -> CodecFn {
    Arc::new(|value: Value| {
        if let Some(chats) = value.get("chats").and_then(Value::as_array) {
            for item in chats {
                if let Some(answer) = item.get("answer")
                    && !answer.is_string()
                {
                    return Err("expected string for optional chat answer".to_owned());
                }
            }
        }
        let decoded: model::BtwChatsState =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Builds and validates the `btw` extension [`Definition`] (`export default Extension.define(...)`).
pub fn definition() -> Definition {
    let mut stores = BTreeMap::new();
    // Each open /btw tab's chat (its question and answer), kept until its tab closes.
    stores.insert(
        "chats".to_owned(),
        StoreEntry::Window(Store::session(
            chats_codec(),
            json!({ "chats": [] }),
            Vec::new(),
        )),
    );

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        stores,
        i18n: Some(english_catalog()),
        ..Default::default()
    })
    .expect("btw extension definition is valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::context::window_store_keys;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn definition_declares_session_chats_store_and_english_catalog() {
        let def = definition();
        assert_eq!(def.id, "btw");
        assert!(def.provides.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());
        assert!(!def.has_renderer);
        assert!(!def.has_main);

        assert_eq!(window_store_keys(&def), vec!["chats"]);
        let StoreEntry::Window(chats) = def.stores.get("chats").expect("chats store") else {
            panic!("expected window store");
        };
        assert_eq!(chats.scope, StoreScope::Session);
        assert_eq!(chats.initial, json!({ "chats": [] }));
        assert!(chats.from.is_empty());

        // Valid chat payloads (with and without optional answer) decode cleanly.
        assert_eq!(
            (chats.schema)(json!({ "chats": [] })).unwrap(),
            json!({ "chats": [] })
        );
        let payload = json!({
            "chats": [
                { "id": "c1", "question": "What does this do?" },
                { "id": "c2", "question": "Why?", "answer": "Because." }
            ]
        });
        assert_eq!((chats.schema)(payload.clone()).unwrap(), payload);

        // Invalid shapes (missing required fields, null optional answer, wrong types) fail.
        assert!((chats.schema)(json!({})).is_err());
        assert!((chats.schema)(json!({ "chats": [{ "id": "c1" }] })).is_err());
        assert!(
            (chats.schema)(json!({
                "chats": [{ "id": "c1", "question": "q", "answer": null }]
            }))
            .is_err()
        );
        assert!(
            (chats.schema)(json!({
                "chats": [{ "id": "c1", "question": "q", "answer": 42 }]
            }))
            .is_err()
        );

        let catalog = def.i18n.as_ref().expect("english catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(catalog.en.get("tab.title").map(String::as_str), Some("/btw"));
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
