//! 1:1 port of `packages/gui-extensions/src/browser/index.ts`.

pub mod activity;
pub mod address;
pub mod analysis;
pub mod binary_tunnel;
pub mod comment;
pub mod connection;
pub mod errors;
pub mod files;
pub mod history;
pub mod ipc;
pub mod policy;
pub mod profile;
pub mod refs;
pub mod i18n;
pub mod link;
pub mod contract;
pub mod cdp;
pub mod diagnostics;
pub mod icon;
pub mod network;
pub mod restore;
pub mod model;

use crate::gui_extensions::sdk::core::{
    Catalog, CodecFn, Definition, Extension, Ipc, IpcRef, Store, StoreEntry,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier (`id: "browser"`).
pub const EXTENSION_ID: &str = "browser";

/// Lazy IPC reference for the desktop browser pane (`Ipc.ref<typeof BrowserPane>("browser.pane")`).
pub fn pane_ipc_ref() -> IpcRef {
    Ipc::r#ref(ipc::BROWSER_PANE_ID)
}

/// Validates a non-negative integer for the `refs` main store
/// (`Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))`).
fn refs_codec() -> CodecFn {
    Arc::new(|value: Value| {
        if let Some(n) = value.as_u64() {
            return Ok(json!(n));
        }
        if let Some(f) = value.as_f64()
            && f.is_finite()
            && f >= 0.0
            && f.fract() == 0.0
            && f <= (u64::MAX as f64)
        {
            return Ok(json!(f as u64));
        }
        Err("expected a non-negative integer".to_owned())
    })
}

/// Validates the `history` global store payload (`History`).
fn history_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: history::History =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Builds the English-only i18n catalog for the `browser` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `browser/index.ts`.
pub fn definition() -> Definition {
    let provides = BTreeMap::from([
        ("browser".to_owned(), contract::browser_contract().into_token()),
        ("pane".to_owned(), pane_ipc_ref().into_token()),
    ]);

    let stores = BTreeMap::from([
        (
            "refs".to_owned(),
            StoreEntry::Main(Store::main(refs_codec(), json!(0), Vec::new())),
        ),
        (
            "history".to_owned(),
            StoreEntry::Window(Store::global(
                history_codec(),
                json!({ "visits": [] }),
                Vec::new(),
            )),
        ),
    ]);

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(i18n_catalog()),
        provides,
        stores,
        ..Definition::default()
    })
    .expect("browser extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::core::StoreScope;

    #[test]
    fn defines_browser_extension_manifest_tokens_and_stores() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "browser");
        assert!(def.legacy.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());

        let browser_token = def.provides.get("browser").expect("browser contract token");
        assert_eq!(browser_token.kind(), "contract");
        assert_eq!(browser_token.id(), contract::BROWSER_CONTRACT_ID);

        let pane_token = def.provides.get("pane").expect("pane ipc ref token");
        assert_eq!(pane_token.kind(), "ipc");
        assert_eq!(pane_token.id(), ipc::BROWSER_PANE_ID);
        assert!(pane_token.is_ipc_ref());

        let usable = Extension::usable(&def);
        assert!(usable.contains_key("browser"));
        assert!(usable.contains_key("pane"));

        match def.stores.get("refs").expect("refs main store") {
            StoreEntry::Main(store) => {
                assert_eq!(store.scope, "main");
                assert_eq!(store.initial, json!(0));
                assert!(store.from.is_empty());
                assert_eq!((store.schema)(json!(0)).unwrap(), json!(0));
                assert_eq!((store.schema)(json!(128)).unwrap(), json!(128));
                assert!((store.schema)(json!(-1)).is_err());
                assert!((store.schema)(json!(1.5)).is_err());
                assert!((store.schema)(json!("0")).is_err());
            }
            other => panic!("expected main store for refs, got {other:?}"),
        }

        match def.stores.get("history").expect("history global store") {
            StoreEntry::Window(store) => {
                assert_eq!(store.scope, StoreScope::Global);
                assert_eq!(store.initial, json!({ "visits": [] }));
                assert!(store.from.is_empty());
                assert_eq!(
                    (store.schema)(json!({ "visits": [] })).unwrap(),
                    json!({ "visits": [] })
                );
                let sample = json!({
                    "visits": [{ "url": "https://example.com", "title": "Example" }]
                });
                assert_eq!((store.schema)(sample.clone()).unwrap(), sample);
                assert!((store.schema)(json!({ "visits": "bad" })).is_err());
            }
            other => panic!("expected global window store for history, got {other:?}"),
        }

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(
            catalog.en.get("tab.title").map(String::as_str),
            Some("Browser")
        );
        assert!(catalog.locales.is_empty());

        let mut main_def = def.clone();
        main_def.has_main = true;
        assert!(Extension::ipcs_provided(std::slice::from_ref(&def), &[main_def]).is_ok());
        assert!(Extension::compose(vec![def]).is_ok());
    }
}
