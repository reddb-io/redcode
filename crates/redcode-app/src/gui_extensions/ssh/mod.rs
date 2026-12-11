//! 1:1 port of `packages/gui-extensions/src/ssh/index.ts`.

pub mod askpass;
pub mod bootstrap;
pub mod command;
pub mod remote_cli;
pub mod target;
pub mod windows;
pub mod i18n;
pub mod name;
pub mod contract;
pub mod state;

use crate::gui_extensions::sdk::core::{
    Catalog, CodecFn, Definition, Extension, MainStoreFrom, Store, StoreEntry,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Extension identifier (`id: "ssh"`).
pub const EXTENSION_ID: &str = "ssh";

fn servers_codec() -> CodecFn {
    Arc::new(|value: Value| {
        let decoded: Vec<contract::SshConfig> =
            serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Builds the English-only i18n catalog for the `ssh` extension (Rule 8).
pub fn i18n_catalog() -> Catalog {
    Catalog {
        en: i18n::en::DICT
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect(),
        locales: BTreeMap::new(),
    }
}

/// Extension manifest matching `export default Extension.define(...)` in `ssh/index.ts`.
pub fn definition() -> Definition {
    let provides = BTreeMap::from([("ssh".to_owned(), contract::Ssh::ipc().into_token())]);

    let stores = BTreeMap::from([(
        "servers".to_owned(),
        StoreEntry::Main(Store::main(
            servers_codec(),
            json!([]),
            vec![MainStoreFrom::Settings {
                settings: "ssh.servers".to_owned(),
                file: None,
            }],
        )),
    )]);

    Extension::define(Definition {
        id: EXTENSION_ID.to_owned(),
        i18n: Some(i18n_catalog()),
        provides,
        stores,
        ..Definition::default()
    })
    .expect("ssh extension definition must be valid")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defines_ssh_extension_manifest_ipc_and_servers_store() {
        let def = definition();
        assert_eq!(def.id, EXTENSION_ID);
        assert_eq!(def.id, "ssh");
        assert!(def.legacy.is_empty());
        assert!(def.uses.is_empty());
        assert!(def.requires.is_empty());

        let ssh_token = def.provides.get("ssh").expect("ssh ipc token");
        assert_eq!(ssh_token.kind(), "ipc");
        assert_eq!(ssh_token.id(), contract::SSH_IPC_ID);
        assert!(!ssh_token.is_ipc_ref());

        match def.stores.get("servers").expect("servers main store") {
            StoreEntry::Main(store) => {
                assert_eq!(store.scope, "main");
                assert_eq!(store.initial, json!([]));
                assert_eq!(
                    store.from,
                    vec![MainStoreFrom::Settings {
                        settings: "ssh.servers".to_owned(),
                        file: None,
                    }]
                );
                assert_eq!((store.schema)(json!([])).unwrap(), json!([]));
                let valid = json!([{ "id": "srv-1", "target": "dev@host", "name": "Dev" }]);
                assert_eq!((store.schema)(valid.clone()).unwrap(), valid);
                assert!((store.schema)(json!([{ "id": "srv-1" }])).is_err());
                assert!((store.schema)(json!({})).is_err());
            }
            other => panic!("expected main store for servers, got {other:?}"),
        }

        let catalog = def.i18n.as_ref().expect("english i18n catalog");
        assert_eq!(catalog.en.len(), i18n::en::DICT.len());
        assert_eq!(catalog.en.get("label").map(String::as_str), Some("SSH"));
        assert!(catalog.locales.is_empty());

        let mut main_def = def.clone();
        main_def.has_main = true;
        assert!(Extension::ipcs_provided(std::slice::from_ref(&def), &[main_def]).is_ok());
        assert!(Extension::compose(vec![def]).is_ok());
    }
}
