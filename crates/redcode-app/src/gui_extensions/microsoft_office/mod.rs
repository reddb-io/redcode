//! 1:1 port of `packages/gui-extensions/src/microsoft-office/index.ts`.
//!
//! Read-only previews of Word, Excel and PowerPoint files in the file view.

pub mod fonts;
pub mod links;
pub mod paper;
pub mod sheet_cells;
pub mod slide_text;
pub mod word_protocol;
pub mod worker_rpc;
pub mod sheet_protocol;
pub mod slide_protocol;
pub mod i18n;
pub mod sheet_paint;
pub mod sheet_frame;
pub mod slide_fonts;

use crate::gui_extensions::sdk::core::{Catalog, Definition, Extension};
use std::collections::BTreeMap;

/// Extension identifier (`id: "microsoft-office"`).
pub const EXTENSION_ID: &str = "microsoft-office";

/// Builds the English-only i18n catalog for the `microsoft-office` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `microsoft-office/index.ts`.
pub fn definition() -> Definition {
    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(i18n_catalog()),
        ..Definition::default()
    })
    .expect("microsoft-office extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_microsoft_office_extension_manifest() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "microsoft-office");
        assert!(def.legacy.is_empty());
        assert!(def.os.is_none());
        assert!(def.provides.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());
        assert!(def.stores.is_empty());

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("sheet.tabs").map(String::as_str),
            Some("Sheets")
        );
        assert!(catalog.locales.is_empty());

        assert!(Extension::compose(vec![def]).is_ok());
    }
}
