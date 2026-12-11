//! 1:1 port of `packages/gui-extensions/src/design/index.ts`.
//!
//! Extension manifest for the headless `design` GUI extension (English-only — Rule 8).

pub mod state;
pub mod i18n;
pub mod model;

use crate::gui_extensions::browser::contract::browser_contract;
use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension};
use std::collections::BTreeMap;

/// Extension identifier matching `id: "design"` in `design/index.ts`.
pub const EXTENSION_ID: &str = "design";

fn english_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Builds and validates the `design` extension [`Definition`] (`export default Extension.define(...)`).
///
/// The desktop Design workspace reuses a session-owned browser view via the optional `browser` contract.
pub fn definition() -> Definition {
    let uses = BTreeMap::from([("browser".to_owned(), browser_contract().into_token())]);
    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        uses,
        i18n: Some(english_catalog()),
        ..Default::default()
    })
    .expect("design extension definition is valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_declares_browser_use_and_english_catalog() {
        let def = definition();
        assert_eq!(def.id, "design");
        assert!(def.provides.is_empty());
        assert!(def.requires.is_empty());
        assert!(def.stores.is_empty());
        assert!(!def.has_renderer);
        assert!(!def.has_main);

        assert_eq!(def.uses.len(), 1);
        let browser = def.uses.get("browser").expect("browser dependency");
        assert_eq!(browser.kind(), "contract");
        assert_eq!(browser.id(), "browser");

        let usable = Extension::usable(&def);
        assert!(usable.contains_key("browser"));

        let catalog = def.i18n.as_ref().expect("english catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(catalog.en.get("tab.title").map(String::as_str), Some("Design"));
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
