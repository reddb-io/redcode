//! 1:1 port of `packages/gui-extensions/src/pairing/contract.ts`.

use crate::gui_extensions::sdk::{CodecFn, Ipc, IpcMethodSpec, IpcSpec};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

/// IPC token identifier matching `Pairing` in `packages/gui-extensions/src/pairing/contract.ts`.
pub const PAIRING_IPC_ID: &str = "pairing";

fn json_codec<T>() -> CodecFn
where
    T: serde::de::DeserializeOwned + Serialize,
{
    Arc::new(|value: Value| {
        let decoded: T = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Built [`Ipc`] token matching `export const Pairing = Ipc.define(...)` in `pairing/contract.ts`.
pub static PAIRING_IPC: LazyLock<Ipc> = LazyLock::new(|| {
    let bool_codec = json_codec::<bool>();
    let mut methods = BTreeMap::new();
    methods.insert(
        "screenActive".to_owned(),
        IpcMethodSpec {
            has_input: false,
            input: None,
            output: Some(Arc::clone(&bool_codec)),
        },
    );
    methods.insert(
        "setScreenActive".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(bool_codec),
            output: None,
        },
    );

    Ipc::define(IpcSpec {
        id: PAIRING_IPC_ID.to_owned(),
        state: None,
        methods,
        events: BTreeMap::new(),
    })
});

/// Keeps this machine's display awake while another device uses it.
///
/// The window asks the local server for addresses and pairing codes through its own `ServerRef`;
/// only the display sleep blocker needs the main process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pairing;

impl Pairing {
    /// IPC channel identifier (`"pairing"`).
    pub const ID: &'static str = PAIRING_IPC_ID;

    /// Returns the runtime [`Ipc`] token with validated codecs for every method.
    pub fn ipc() -> Ipc {
        PAIRING_IPC.clone()
    }

    /// Returns a clone of the underlying [`IpcSpec`].
    pub fn spec() -> IpcSpec {
        PAIRING_IPC.spec.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::AbortSignal;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, Bridge, BridgeCallRequest, BridgeListener, BridgeUnsubscribe, SubscribeReply,
    };
    use crate::runtime::extension::ipc::create_ipc_clients;
    use serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn pairing_ipc_spec_validates_screen_active_and_set_screen_active() {
        assert_eq!(Pairing::ID, "pairing");

        let ipc = Pairing::ipc();
        assert_eq!(ipc.id, "pairing");
        assert_eq!(ipc.spec.id, "pairing");
        assert!(ipc.spec.state.is_none());
        assert!(ipc.spec.events.is_empty());
        assert_eq!(ipc.spec.methods.len(), 2);

        let screen_active = ipc
            .spec
            .methods
            .get("screenActive")
            .expect("screenActive method");
        assert!(!screen_active.has_input);
        assert!(screen_active.input.is_none());
        let output_codec = screen_active.output.as_ref().expect("output codec");
        assert_eq!(output_codec(json!(true)).unwrap(), json!(true));
        assert_eq!(output_codec(json!(false)).unwrap(), json!(false));
        assert!(output_codec(json!("true")).is_err());
        assert!(output_codec(json!(1)).is_err());
        assert!(output_codec(Value::Null).is_err());

        let set_screen_active = ipc
            .spec
            .methods
            .get("setScreenActive")
            .expect("setScreenActive method");
        assert!(set_screen_active.has_input);
        assert!(set_screen_active.output.is_none());
        let input_codec = set_screen_active.input.as_ref().expect("input codec");
        assert_eq!(input_codec(json!(true)).unwrap(), json!(true));
        assert_eq!(input_codec(json!(false)).unwrap(), json!(false));
        assert!(input_codec(json!("false")).is_err());
        assert!(input_codec(Value::Null).is_err());

        assert_eq!(Pairing::spec().id, "pairing");
    }

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<BridgeListener>>>,
        screen_active: Arc<Mutex<bool>>,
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
                    state: None,
                })
            })
        }

        fn call(
            &self,
            request: BridgeCallRequest,
            _signal: Option<AbortSignal>,
        ) -> BoxFuture<'static, Result<Value, String>> {
            let screen_active = Arc::clone(&self.screen_active);
            Box::pin(async move {
                match request.method.as_str() {
                    "screenActive" => Ok(Value::Bool(*screen_active.lock().unwrap())),
                    "setScreenActive" => {
                        let next = request
                            .input
                            .as_bool()
                            .ok_or_else(|| "expected boolean".to_owned())?;
                        *screen_active.lock().unwrap() = next;
                        Ok(Value::Null)
                    }
                    other => Err(format!("unexpected method: {other}")),
                }
            })
        }
    }

    #[tokio::test]
    async fn pairing_ipc_works_with_ipc_clients_runtime() {
        let bridge = Arc::new(FakeBridge {
            listeners: Arc::new(Mutex::new(Vec::new())),
            screen_active: Arc::new(Mutex::new(false)),
        });
        let ipcs = create_ipc_clients(Some(bridge));
        let token = Pairing::ipc();
        let _ = ipcs.client(&token);
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }

        let client = ipcs.client(&token).expect("pairing client available");
        assert_eq!(client.state(), None);

        assert_eq!(
            client.call("screenActive", None, None).await.unwrap(),
            Some(json!(false))
        );
        assert_eq!(
            client
                .call("setScreenActive", Some(json!(true)), None)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            client.call("screenActive", None, None).await.unwrap(),
            Some(json!(true))
        );
        assert!(
            client
                .call("setScreenActive", Some(json!("invalid")), None)
                .await
                .is_err()
        );

        ipcs.dispose();
    }
}
