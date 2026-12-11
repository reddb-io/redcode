//! 1:1 port of `packages/gui-extensions/src/debug/index.ts`.
//!
//! Extension manifest for the headless `debug` GUI extension (English-only — Rule 8).

pub mod metrics;
pub mod i18n;

use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension};
use std::collections::BTreeMap;

/// Extension identifier matching `id: "debug"` in `debug/index.ts`.
pub const EXTENSION_ID: &str = "debug";

fn english_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Builds and validates the `debug` extension [`Definition`] (`export default Extension.define(...)`).
pub fn definition() -> Definition {
    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(english_catalog()),
        ..Default::default()
    })
    .expect("debug extension definition is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_matches_manifest_metadata_and_english_catalog() {
        let def = definition();
        assert_eq!(def.id, "debug");
        assert!(def.legacy.is_empty());
        assert!(def.os.is_none());
        assert!(def.provides.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());
        assert!(def.stores.is_empty());
        assert!(!def.has_renderer);
        assert!(!def.has_main);

        let catalog = def.i18n.as_ref().expect("english catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("command.toggle").map(String::as_str),
            Some("Toggle debug bar")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
