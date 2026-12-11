//! 1:1 port of `packages/gui-extensions/src/context/index.ts`.

pub mod export;
pub mod format;
pub mod i18n;
pub mod catalog;
pub mod spending;

use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension};
use std::collections::BTreeMap;

/// Extension identifier (`id: "context"`).
pub const EXTENSION_ID: &str = "context";

/// Legacy extension ids migrated onto `context` (`legacy: ["usage"]`).
pub const LEGACY_IDS: &[&str] = &["usage"];

/// Builds the English-only i18n catalog for the `context` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `context/index.ts`.
pub fn definition() -> Definition {
    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        legacy: LEGACY_IDS.iter().map(|&id| id.to_owned()).collect(),
        i18n: Some(i18n_catalog()),
        ..Definition::default()
    })
    .expect("context extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_context_extension_manifest_with_usage_legacy_id() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "context");
        assert_eq!(def.legacy, vec!["usage".to_owned()]);
        assert!(def.provides.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());
        assert!(def.stores.is_empty());

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("tab.title").map(String::as_str),
            Some("Context")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
