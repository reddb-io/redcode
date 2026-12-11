//! 1:1 port of `packages/gui-extensions/src/terminal/index.ts`.

pub mod persistent_connection;
pub mod serialize;
pub mod state;
pub mod title;
pub mod writer;
pub mod focus;
pub mod runtime_adapters;
pub mod terminal_key_event;
pub mod i18n;
pub mod model;

use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension};
use std::collections::BTreeMap;

/// Extension identifier (`id: "terminal"`).
pub const EXTENSION_ID: &str = "terminal";

/// Builds the English-only i18n catalog for the `terminal` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `terminal/index.ts`.
pub fn definition() -> Definition {
    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(i18n_catalog()),
        ..Definition::default()
    })
    .expect("terminal extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_terminal_extension_manifest() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "terminal");
        assert!(def.legacy.is_empty());
        assert!(def.os.is_none());
        assert!(def.provides.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());
        assert!(def.stores.is_empty());

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("tab.title").map(String::as_str),
            Some("Terminal")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
