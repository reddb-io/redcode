//! 1:1 port of `packages/gui-extensions/src/sdk/bridge.ts`.
//!
//! Host-internal contract between the renderer host (`packages/app`) and the main host (`packages/desktop`).
//! Extensions never use this directly; they use `Ipc` tokens.

use crate::gui_extensions::sdk::core::Definition;
pub use crate::runtime::extension::embeds::{
    BridgeBorder, BridgeBounds, BridgeLayout, BridgeViewport, Rgba,
};
use crate::session::requests::websearch::AbortSignal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;

/// One explicit desktop enable-state row. An absent row means there is no setting under that id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnableState {
    /// The extension id the user saved a setting under, including ids from before a rename.
    pub id: String,
    /// The saved setting: true enables the extension; false disables it.
    pub enabled: bool,
}

/// Minimal view of `Pick<Definition, "id" | "legacy">` accepted by [`extension_enabled`].
pub trait DefinitionIdentity {
    fn definition_id(&self) -> &str;
    fn definition_legacy(&self) -> &[String];
}

impl DefinitionIdentity for Definition {
    fn definition_id(&self) -> &str {
        &self.id
    }

    fn definition_legacy(&self) -> &[String] {
        &self.legacy
    }
}

/// Lightweight `{ id, legacy }` value matching `Pick<Definition, "id" | "legacy">`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionIdSpec {
    pub id: String,
    #[serde(default)]
    pub legacy: Vec<String>,
}

impl DefinitionIdentity for ExtensionIdSpec {
    fn definition_id(&self) -> &str {
        &self.id
    }

    fn definition_legacy(&self) -> &[String] {
        &self.legacy
    }
}

/// Resolves desktop enable state without changing stored rows.
///
/// The current id wins, then legacy ids newest first; no matching row means enabled.
/// Both hosts use this rule, including a window's preload snapshot.
pub fn extension_enabled<D: DefinitionIdentity + ?Sized>(
    definition: &D,
    state: &[EnableState],
) -> bool {
    std::iter::once(definition.definition_id())
        .chain(definition.definition_legacy().iter().map(String::as_str))
        .find_map(|id| state.iter().find(|item| item.id == id))
        .is_none_or(|row| row.enabled)
}

/// An extension as the extension manager lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    /// The extension's id.
    pub id: String,
    /// Its display name.
    pub name: String,
    /// Its version; the app's version for built-ins.
    pub version: String,
    /// Ships with the app.
    pub builtin: bool,
    /// The user has it enabled.
    pub enabled: bool,
    /// Changes when an installed archive is replaced or reloaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    /// Why its main entry failed, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A `MenubarItem` as main publishes it to windows that draw their own menu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeMenubarItem {
    /// The menu it goes in.
    pub menu: String,
    /// `${extension}.${id}`.
    pub id: String,
    /// The label.
    pub label: String,
    /// The item it follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The item is enabled now.
    pub enabled: bool,
}

/// A message main pushes to a window.
///
/// - `State`: an Ipc's new state for this window.
/// - `Event`: an Ipc event.
/// - `Available`: an Ipc's provider came or went.
/// - `Extensions`: the installed list changed.
/// - `MenubarItems`: the native menu's extension items changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BridgeMessage {
    State {
        ipc: String,
        state: Value,
    },
    Event {
        ipc: String,
        name: String,
        data: Value,
    },
    Available {
        ipc: String,
        available: bool,
    },
    Extensions {
        list: Vec<Installed>,
    },
    MenubarItems {
        items: Vec<BridgeMenubarItem>,
    },
}

/// Reply returned by [`Bridge::subscribe`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubscribeReply {
    /// The Ipc is provided.
    pub available: bool,
    /// Its encoded state for this window.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<Value>,
}

/// Input payload for [`Bridge::call`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BridgeCallRequest {
    /// The Ipc's id.
    pub ipc: String,
    /// The method's name.
    pub method: String,
    /// The encoded input.
    pub input: Value,
}

/// Server endpoint passed to [`Bridge::configure`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BridgeServerEndpoint {
    /// The server's id.
    pub id: String,
    /// Its base URL.
    pub url: String,
    /// The HTTP basic user name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// The HTTP basic password.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// Archive source passed to [`BridgeManager::install`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BridgeInstallSource {
    /// Archive bytes.
    Bytes(Vec<u8>),
    /// URL to download the archive from.
    Url(String),
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type InitialEnableStateFuture = BoxFuture<'static, Result<Option<Vec<EnableState>>, String>>;
pub type BridgeUnsubscribe = Box<dyn FnOnce() + Send>;
pub type BridgeListener = Box<dyn Fn(&BridgeMessage) + Send + Sync>;

/// Extension manager surface exposed on [`Bridge::manager`].
pub trait BridgeManager: Send + Sync {
    /// Explicit enable-state rows from the existing preload startup reply, including earlier ids.
    /// `None` (or resolving to `None`) means unknown: activation waits for `list()` or a live list.
    fn initial(&self) -> Option<InitialEnableStateFuture> {
        None
    }

    /// The installed extensions, built-ins included.
    fn list(&self) -> BoxFuture<'static, Result<Vec<Installed>, String>>;

    /// Enables an extension.
    fn enable(&self, id: String) -> BoxFuture<'static, Result<(), String>>;

    /// Disables an extension.
    fn disable(&self, id: String) -> BoxFuture<'static, Result<(), String>>;

    /// Reloads an extension's main entry; a failed reload keeps the last good revision.
    fn reload(&self, id: String) -> BoxFuture<'static, Result<(), String>>;

    /// Installs an archive from bytes or a URL.
    fn install(&self, source: BridgeInstallSource) -> BoxFuture<'static, Result<(), String>>;

    /// Removes an installed extension and its stored state. Built-ins refuse.
    fn remove(&self, id: String) -> BoxFuture<'static, Result<(), String>>;

    /// CommonJS renderer bundle of an installed extension.
    fn source(&self, id: String) -> BoxFuture<'static, Result<String, String>>;

    /// The URL of an installed extension's asset.
    fn asset(&self, id: &str, path: &str) -> String;
}

/// What the desktop preload exposes to the renderer host; absent on the web.
pub trait Bridge: Send + Sync {
    /// The app runs packaged, as main's `Build.packaged` says; the window's `Build` reports the same.
    fn packaged(&self) -> bool {
        false
    }

    /// Listens to every message main pushes. Returns a cleanup closure that removes the listener.
    fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe;

    /// Starts state sync for this window. Resolves with the current availability and state.
    fn subscribe(&self, ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>>;

    /// Calls an Ipc method.
    fn call(
        &self,
        request: BridgeCallRequest,
        signal: Option<AbortSignal>,
    ) -> BoxFuture<'static, Result<Value, String>>;

    /// Lays out an embed, or hides it without a layout.
    fn embed(&self, _id: &str, _layout: Option<BridgeLayout>) {}

    /// A JPEG still of an embed.
    fn capture(&self, _id: &str) -> BoxFuture<'static, Result<Option<Vec<u8>>, String>> {
        Box::pin(async { Ok(None) })
    }

    /// Runs a native menubar item from the in-app (Windows) menu.
    fn run_menubar_item(&self, _id: &str) {}

    /// Tells main the current server endpoints so `ServerEndpoints.get(id)` can resolve them.
    fn configure(&self, _servers: &[BridgeServerEndpoint]) {}

    /// The extension manager.
    fn manager(&self) -> Option<&dyn BridgeManager> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, enabled: bool) -> EnableState {
        EnableState {
            id: id.to_owned(),
            enabled,
        }
    }

    #[test]
    fn extension_enabled_resolves_current_then_newest_legacy_then_default_true() {
        let definition = ExtensionIdSpec {
            id: "current".to_owned(),
            legacy: vec!["previous".to_owned(), "older".to_owned()],
        };

        // No setting -> default enabled
        assert!(extension_enabled(&definition, &[]));
        // Old disabled setting -> disabled
        assert!(!extension_enabled(&definition, &[row("older", false)]));
        // Old enabled setting -> enabled
        assert!(extension_enabled(&definition, &[row("older", true)]));
        // Newest old setting ("previous") wins over "older" regardless of row order
        assert!(extension_enabled(
            &definition,
            &[row("older", false), row("previous", true)],
        ));
        assert!(!extension_enabled(
            &definition,
            &[row("older", true), row("previous", false)],
        ));
        // Current enabled setting wins over legacy disabled
        assert!(extension_enabled(
            &definition,
            &[row("previous", false), row("current", true)],
        ));
        // Current disabled setting wins over legacy enabled
        assert!(!extension_enabled(
            &definition,
            &[row("previous", true), row("current", false)],
        ));
    }

    #[test]
    fn extension_enabled_works_with_sdk_definition_directly() {
        let def = Definition {
            id: "details".to_owned(),
            legacy: vec!["legacy.details".to_owned()],
            ..Definition::default()
        };

        assert!(extension_enabled(&def, &[]));
        assert!(!extension_enabled(&def, &[row("legacy.details", false)]));
        assert!(extension_enabled(
            &def,
            &[row("legacy.details", false), row("details", true)],
        ));
    }

    #[test]
    fn bridge_message_serializes_all_five_variants_with_ts_tags() {
        let state_msg = BridgeMessage::State {
            ipc: "ext.state".to_owned(),
            state: json!({ "count": 3 }),
        };
        assert_eq!(
            serde_json::to_value(&state_msg).unwrap(),
            json!({ "type": "state", "ipc": "ext.state", "state": { "count": 3 } })
        );

        let event_msg = BridgeMessage::Event {
            ipc: "ext.ev".to_owned(),
            name: "changed".to_owned(),
            data: json!("ok"),
        };
        assert_eq!(
            serde_json::to_value(&event_msg).unwrap(),
            json!({ "type": "event", "ipc": "ext.ev", "name": "changed", "data": "ok" })
        );

        let available_msg = BridgeMessage::Available {
            ipc: "ext.avail".to_owned(),
            available: true,
        };
        assert_eq!(
            serde_json::to_value(&available_msg).unwrap(),
            json!({ "type": "available", "ipc": "ext.avail", "available": true })
        );

        let ext_msg = BridgeMessage::Extensions {
            list: vec![Installed {
                id: "office".to_owned(),
                name: "Microsoft Office".to_owned(),
                version: "1.0.0".to_owned(),
                builtin: true,
                enabled: true,
                revision: Some("rev-1".to_owned()),
                error: None,
            }],
        };
        let ext_json = serde_json::to_value(&ext_msg).unwrap();
        assert_eq!(ext_json["type"], json!("extensions"));
        assert_eq!(
            serde_json::from_value::<BridgeMessage>(ext_json).unwrap(),
            ext_msg
        );

        let menu_msg = BridgeMessage::MenubarItems {
            items: vec![BridgeMenubarItem {
                menu: "File".to_owned(),
                id: "office.open".to_owned(),
                label: "Open".to_owned(),
                after: Some("file.new".to_owned()),
                enabled: true,
            }],
        };
        let menu_json = serde_json::to_value(&menu_msg).unwrap();
        assert_eq!(menu_json["type"], json!("menubarItems"));
        assert_eq!(
            serde_json::from_value::<BridgeMessage>(menu_json).unwrap(),
            menu_msg
        );
    }

    #[test]
    fn bridge_server_endpoint_and_subscribe_reply_round_trip() {
        let endpoint = BridgeServerEndpoint {
            id: "srv-1".to_owned(),
            url: "http://127.0.0.1:4096".to_owned(),
            username: Some("admin".to_owned()),
            password: None,
        };
        let val = serde_json::to_value(&endpoint).unwrap();
        assert!(val.get("password").is_none());
        assert_eq!(
            serde_json::from_value::<BridgeServerEndpoint>(val).unwrap(),
            endpoint
        );

        let reply = SubscribeReply {
            available: false,
            state: None,
        };
        let rval = serde_json::to_value(&reply).unwrap();
        assert!(rval.get("state").is_none());
        assert_eq!(
            serde_json::from_value::<SubscribeReply>(rval).unwrap(),
            reply
        );
    }

    #[tokio::test]
    async fn bridge_default_methods_provide_safe_fallbacks() {
        struct MinimalBridge;

        impl Bridge for MinimalBridge {
            fn on(&self, _listener: BridgeListener) -> BridgeUnsubscribe {
                Box::new(|| {})
            }

            fn subscribe(&self, _ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>> {
                Box::pin(async {
                    Ok(SubscribeReply {
                        available: false,
                        state: None,
                    })
                })
            }

            fn call(
                &self,
                _request: BridgeCallRequest,
                _signal: Option<AbortSignal>,
            ) -> BoxFuture<'static, Result<Value, String>> {
                Box::pin(async { Ok(Value::Null) })
            }
        }

        let bridge = MinimalBridge;
        assert!(!bridge.packaged());
        assert!(bridge.manager().is_none());
        bridge.embed("embed-1", None);
        bridge.run_menubar_item("ext.action");
        bridge.configure(&[]);
        assert_eq!(bridge.capture("embed-1").await.unwrap(), None);
    }
}
