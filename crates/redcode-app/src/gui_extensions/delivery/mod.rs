//! 1:1 port of `packages/gui-extensions/src/delivery/index.ts`.

pub mod artifact_preview;
pub mod resources_model;
pub mod i18n;
pub mod artifacts;
pub mod automations;
pub mod hooks;
pub mod monitors;
pub mod resources;

use crate::gui_extensions::review::contract::changes_contract;
use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension};
use std::collections::BTreeMap;

/// Extension identifier (`id: "delivery"`).
pub const EXTENSION_ID: &str = "delivery";

/// Builds the English-only i18n catalog for the `delivery` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `delivery/index.ts`.
pub fn definition() -> Definition {
    let uses = BTreeMap::from([("changes".to_owned(), changes_contract().into_token())]);

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(i18n_catalog()),
        uses,
        ..Definition::default()
    })
    .expect("delivery extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::review::contract::CHANGES_CONTRACT_ID;

    #[test]
    fn defines_delivery_extension_manifest_with_changes_dependency() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "delivery");
        assert!(def.legacy.is_empty());
        assert!(def.provides.is_empty());
        assert!(def.requires.is_empty());
        assert!(def.stores.is_empty());

        let changes = def.uses.get("changes").expect("changes optional dependency");
        assert_eq!(changes.kind(), "contract");
        assert_eq!(changes.id(), CHANGES_CONTRACT_ID);

        let usable = Extension::usable(&def);
        assert_eq!(
            usable.get("changes").expect("usable changes token").id(),
            CHANGES_CONTRACT_ID
        );

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(catalog.en.get("title").map(String::as_str), Some("Delivery"));
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
