//! 1:1 port of `packages/app/src/runtime/extension/panel-keys.ts`.

use crate::gui_extensions::sdk::registries::Panel;
use std::collections::BTreeMap;

/// A panel contribution paired with the id of the extension that registered it.
#[derive(Clone)]
pub struct PanelProviderItem {
    pub extension: String,
    pub value: Panel,
}

/// The key the host stores a panel tab under (`${extension}:${id}`).
pub fn panel_key(extension: &str, id: &str) -> String {
    format!("{extension}:{id}")
}

/// The stored keys the panels map with `Panel::legacy`, each to the key of the tab it is now.
pub fn legacy_keys(providers: &[PanelProviderItem]) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for item in providers {
        for (key, id) in &item.value.legacy {
            map.insert(key.clone(), panel_key(&item.extension, id));
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::registries::PanelRegion;
    use std::sync::Arc;

    fn panel_with_legacy(id: &str, legacy: &[(&str, &str)]) -> Panel {
        Panel {
            id: id.to_owned(),
            region: PanelRegion::Side,
            wide: false,
            transient: false,
            legacy: legacy
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            normalize: None,
            mobile: None,
            list: Arc::new(|_| Vec::new()),
            render: Arc::new(|_| String::new()),
            close: None,
            focus: None,
        }
    }

    #[test]
    fn panel_key_joins_extension_and_tab_id_with_colon() {
        assert_eq!(panel_key("context", "main"), "context:main");
        assert_eq!(panel_key("review", "changes"), "review:changes");
        assert_eq!(panel_key("files", "src/app.ts"), "files:src/app.ts");
    }

    // 1:1 port of the panel key migration rows in `packages/app/test-browser/extension-migrations.test.ts`
    #[test]
    fn legacy_keys_maps_context_and_usage_context_to_context_main() {
        let providers = vec![PanelProviderItem {
            extension: "context".to_owned(),
            value: panel_with_legacy(
                "main",
                &[("usage:context", "main"), ("context", "main")],
            ),
        }];

        let map = legacy_keys(&providers);
        assert_eq!(
            map.get("usage:context").map(String::as_str),
            Some("context:main")
        );
        assert_eq!(map.get("context").map(String::as_str), Some("context:main"));
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn legacy_keys_handles_empty_maps_multiple_providers_and_later_overrides() {
        let providers = vec![
            PanelProviderItem {
                extension: "empty".to_owned(),
                value: panel_with_legacy("none", &[]),
            },
            PanelProviderItem {
                extension: "first".to_owned(),
                value: panel_with_legacy("a", &[("shared", "old"), ("only-first", "tab1")]),
            },
            PanelProviderItem {
                extension: "second".to_owned(),
                value: panel_with_legacy("b", &[("shared", "new")]),
            },
        ];

        let map = legacy_keys(&providers);
        assert_eq!(
            map.get("only-first").map(String::as_str),
            Some("first:tab1")
        );
        assert_eq!(map.get("shared").map(String::as_str), Some("second:new"));
        assert_eq!(map.len(), 2);
    }
}
