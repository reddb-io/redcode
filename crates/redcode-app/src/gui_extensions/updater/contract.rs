//! 1:1 port of `packages/gui-extensions/src/updater/contract.ts`.

use crate::gui_extensions::sdk::{CodecFn, Ipc, IpcMethodSpec, IpcSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

/// IPC token identifier matching `Updater` in `packages/gui-extensions/src/updater/contract.ts`.
pub const UPDATER_IPC_ID: &str = "updater";

/// IPC state payload pushed by the updater extension (`Schema.Struct({ upgradable: Schema.Boolean })`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdaterState {
    /// Whether the app runs the CLI of a Redcode installation, the only CLI `redcode upgrade` can update.
    pub upgradable: bool,
}

fn json_codec<T>() -> CodecFn
where
    T: serde::de::DeserializeOwned + Serialize,
{
    Arc::new(|value: Value| {
        let decoded: T = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

fn null_codec() -> CodecFn {
    Arc::new(|value: Value| {
        if value.is_null() {
            Ok(Value::Null)
        } else {
            Err(format!("expected null, got {value}"))
        }
    })
}

/// Built [`Ipc`] token matching `export const Updater = Ipc.define(...)` in `updater/contract.ts`.
pub static UPDATER_IPC: LazyLock<Ipc> = LazyLock::new(|| {
    let mut methods = BTreeMap::new();
    // Public release metadata as JSON text, cached in main across windows. Null while unavailable.
    methods.insert(
        "releases".to_owned(),
        IpcMethodSpec {
            has_input: false,
            input: None,
            output: Some(json_codec::<Option<String>>()),
        },
    );
    // Quits the app and runs the installation's `redcode upgrade` in a detached process.
    methods.insert(
        "upgrade".to_owned(),
        IpcMethodSpec {
            has_input: false,
            input: None,
            output: None,
        },
    );

    let mut events = BTreeMap::new();
    // The app menu asks the focused window to check for updates.
    events.insert("check".to_owned(), null_codec());

    Ipc::define(IpcSpec {
        id: UPDATER_IPC_ID.to_owned(),
        state: Some(json_codec::<UpdaterState>()),
        methods,
        events,
    })
});

/// Updates run the installation's `redcode upgrade`, which updates the CLI, the design app and the desktop together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Updater;

impl Updater {
    /// IPC channel identifier (`"updater"`).
    pub const ID: &'static str = UPDATER_IPC_ID;

    /// Returns the runtime [`Ipc`] token with validated codecs for state, methods, and events.
    pub fn ipc() -> Ipc {
        UPDATER_IPC.clone()
    }

    /// Returns a clone of the underlying [`IpcSpec`].
    pub fn spec() -> IpcSpec {
        UPDATER_IPC.spec.clone()
    }

    /// Decodes a pushed state payload into [`UpdaterState`].
    pub fn decode_state(value: Value) -> Result<UpdaterState, String> {
        serde_json::from_value(value).map_err(|err| err.to_string())
    }

    /// Decodes the `releases` method output (`Schema.NullOr(Schema.String)`).
    pub fn decode_releases(value: Value) -> Result<Option<String>, String> {
        serde_json::from_value(value).map_err(|err| err.to_string())
    }

    /// Validates the `check` event payload (`Schema.Null`).
    pub fn decode_check_event(value: Value) -> Result<(), String> {
        if value.is_null() {
            Ok(())
        } else {
            Err(format!("expected null check event payload, got {value}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::AbortSignal;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, Bridge, BridgeCallRequest, BridgeListener, BridgeMessage, BridgeUnsubscribe,
        SubscribeReply,
    };
    use crate::runtime::extension::ipc::create_ipc_clients;
    use serde_json::json;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn updater_ipc_spec_matches_contract_schemas() {
        let ipc = Updater::ipc();
        assert_eq!(Updater::ID, "updater");
        assert_eq!(ipc.id, "updater");
        assert_eq!(ipc.spec.id, "updater");

        let state_codec = ipc.spec.state.as_ref().expect("state codec");
        assert_eq!(
            state_codec(json!({ "upgradable": true })).unwrap(),
            json!({ "upgradable": true })
        );
        assert!(state_codec(json!({ "upgradable": "yes" })).is_err());
        assert_eq!(
            Updater::decode_state(json!({ "upgradable": false })).unwrap(),
            UpdaterState { upgradable: false }
        );

        let releases = ipc.spec.methods.get("releases").expect("releases method");
        assert!(!releases.has_input);
        assert!(releases.input.is_none());
        let releases_out = releases.output.as_ref().expect("releases output codec");
        assert_eq!(releases_out(Value::Null).unwrap(), Value::Null);
        assert_eq!(releases_out(json!("[]")).unwrap(), json!("[]"));
        assert!(releases_out(json!(42)).is_err());
        assert_eq!(Updater::decode_releases(Value::Null).unwrap(), None);
        assert_eq!(
            Updater::decode_releases(json!("[{\"tag_name\":\"v1.0.0\"}]")).unwrap(),
            Some("[{\"tag_name\":\"v1.0.0\"}]".to_owned())
        );

        let upgrade = ipc.spec.methods.get("upgrade").expect("upgrade method");
        assert!(!upgrade.has_input);
        assert!(upgrade.input.is_none());
        assert!(upgrade.output.is_none());

        let check_event = ipc.spec.events.get("check").expect("check event codec");
        assert_eq!(check_event(Value::Null).unwrap(), Value::Null);
        assert!(check_event(json!("now")).is_err());
        assert!(Updater::decode_check_event(Value::Null).is_ok());
        assert!(Updater::decode_check_event(json!(true)).is_err());
    }

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<BridgeListener>>>,
        releases_reply: Value,
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl FakeBridge {
        fn emit(&self, message: BridgeMessage) {
            for listener in self.listeners.lock().unwrap().iter() {
                listener(&message);
            }
        }
    }

    impl Bridge for FakeBridge {
        fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe {
            self.listeners.lock().unwrap().push(listener);
            Box::new(|| {})
        }

        fn subscribe(&self, _ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>> {
            Box::pin(async {
                Ok(SubscribeReply {
                    available: true,
                    state: Some(json!({ "upgradable": true })),
                })
            })
        }

        fn call(
            &self,
            request: BridgeCallRequest,
            _signal: Option<AbortSignal>,
        ) -> BoxFuture<'static, Result<Value, String>> {
            self.calls.lock().unwrap().push(request.method.clone());
            let reply = if request.method == "releases" {
                self.releases_reply.clone()
            } else {
                Value::Null
            };
            Box::pin(async move { Ok(reply) })
        }
    }

    #[tokio::test]
    async fn updater_ipc_integrates_with_ipc_clients_runtime() {
        let bridge = Arc::new(FakeBridge {
            listeners: Arc::new(Mutex::new(Vec::new())),
            releases_reply: json!("[{\"tag_name\":\"v2.0.0\"}]"),
            calls: Arc::new(Mutex::new(Vec::new())),
        });
        let ipcs = create_ipc_clients(Some(bridge.clone()));
        let token = Updater::ipc();

        let _ = ipcs.client(&token);
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }

        let client = ipcs.client(&token).expect("updater available");
        assert_eq!(
            Updater::decode_state(client.state().unwrap()).unwrap(),
            UpdaterState { upgradable: true }
        );

        let checks = Arc::new(AtomicUsize::new(0));
        let checks_cb = Arc::clone(&checks);
        let unsub = client.on("check", move |payload| {
            assert_eq!(payload, Value::Null);
            checks_cb.fetch_add(1, Ordering::SeqCst);
        });

        bridge.emit(BridgeMessage::Event {
            ipc: "updater".to_owned(),
            name: "check".to_owned(),
            data: Value::Null,
        });
        assert_eq!(checks.load(Ordering::SeqCst), 1);
        unsub();

        let releases = client.call("releases", None, None).await.unwrap().unwrap();
        assert_eq!(
            Updater::decode_releases(releases).unwrap().as_deref(),
            Some("[{\"tag_name\":\"v2.0.0\"}]")
        );

        let upgrade = client.call("upgrade", None, None).await.unwrap();
        assert_eq!(upgrade, None);
        assert_eq!(*bridge.calls.lock().unwrap(), vec!["releases", "upgrade"]);

        ipcs.dispose();
    }
}
