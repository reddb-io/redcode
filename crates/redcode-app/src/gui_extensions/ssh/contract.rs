//! 1:1 port of `packages/gui-extensions/src/ssh/contract.ts`.

pub use super::name::SshStage;
use super::name::{SshNameConfig, SshServerItem};
use crate::gui_extensions::sdk::{CodecFn, Ipc, IpcMethodSpec, IpcSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

/// IPC token identifier matching `Ssh` in `packages/gui-extensions/src/ssh/contract.ts`.
pub const SSH_IPC_ID: &str = "ssh";

/// Saved SSH server configuration (`SshConfig` in `ssh/contract.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshConfig {
    pub id: String,
    pub target: String,
    pub name: String,
}

impl From<&SshConfig> for SshNameConfig {
    fn from(value: &SshConfig) -> Self {
        Self {
            name: value.name.clone(),
            target: value.target.clone(),
        }
    }
}

/// Forwarded HTTP endpoint for a ready SSH server (`SshHttp` in `ssh/contract.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshHttp {
    pub url: String,
    pub password: String,
}

/// Interactive authentication/confirmation prompt from an SSH attempt (`SshPrompt` in `ssh/contract.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshPrompt {
    pub id: String,
    pub text: String,
    pub confirm: bool,
}

/// Structured failure category on [`SshItem::error`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshError {
    Connection,
    Input,
    Platform,
    Version,
    Install,
    Service,
    HostKey,
    SshMissing,
    Unpublished,
}

/// Live state of one SSH connection (`SshItem` in `ssh/contract.ts`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshItem {
    pub config: SshConfig,
    pub saved: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    pub stage: SshStage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http: Option<SshHttp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<SshPrompt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authenticating_elsewhere: Option<bool>,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<SshError>,
}

impl From<&SshItem> for SshServerItem {
    fn from(value: &SshItem) -> Self {
        Self {
            stage: value.stage,
            authenticating_elsewhere: value.authenticating_elsewhere,
        }
    }
}

/// Snapshot of all SSH servers pushed over IPC (`SshState` in `ssh/contract.ts`).
///
/// `revision` grows with every push, so a caller can wait for the state that follows its request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshState {
    pub servers: Vec<SshItem>,
    pub revision: u64,
}

/// Input payload for `Ssh.methods.start` (`SshStart` in `ssh/contract.ts`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshStart {
    pub id: String,
    pub target: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<bool>,
}

/// Input payload `{ id }` for `resolve`, `cancel`, and `forget`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshIdInput {
    pub id: String,
}

/// Input payload `{ id, prompt, value }` for `Ssh.methods.respond`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshRespondInput {
    pub id: String,
    pub prompt: String,
    pub value: String,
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

/// Built [`Ipc`] token matching `export const Ssh = Ipc.define(...)` in `ssh/contract.ts`.
pub static SSH_IPC: LazyLock<Ipc> = LazyLock::new(|| {
    let id_codec = json_codec::<SshIdInput>();
    let mut methods = BTreeMap::new();
    methods.insert(
        "start".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(json_codec::<SshStart>()),
            output: Some(json_codec::<u64>()),
        },
    );
    methods.insert(
        "resolve".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(Arc::clone(&id_codec)),
            output: Some(json_codec::<Option<SshHttp>>()),
        },
    );
    methods.insert(
        "respond".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(json_codec::<SshRespondInput>()),
            output: None,
        },
    );
    methods.insert(
        "cancel".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(Arc::clone(&id_codec)),
            output: None,
        },
    );
    methods.insert(
        "forget".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(id_codec),
            output: None,
        },
    );

    Ipc::define(IpcSpec {
        id: SSH_IPC_ID.to_owned(),
        state: Some(json_codec::<SshState>()),
        methods,
        events: BTreeMap::new(),
    })
});

/// SSH connections, owned by the main process. Prompts reach only the window that started the attempt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ssh;

impl Ssh {
    /// IPC channel identifier (`"ssh"`).
    pub const ID: &'static str = SSH_IPC_ID;

    /// Returns the runtime [`Ipc`] token with validated codecs for state and every method.
    pub fn ipc() -> Ipc {
        SSH_IPC.clone()
    }

    /// Returns a clone of the underlying [`IpcSpec`].
    pub fn spec() -> IpcSpec {
        SSH_IPC.spec.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, Bridge, BridgeCallRequest, BridgeListener, BridgeUnsubscribe, SubscribeReply,
    };
    use crate::gui_extensions::sdk::AbortSignal;
    use crate::gui_extensions::ssh::name::{ServerState, ssh_name, ssh_server_state};
    use crate::runtime::extension::ipc::create_ipc_clients;
    use serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn ssh_types_round_trip_wire_format_and_interop_with_name_helpers() {
        let item = SshItem {
            config: SshConfig {
                id: "srv-1".to_owned(),
                target: "ssh -p 2222 deploy@prod.internal".to_owned(),
                name: String::new(),
            },
            saved: true,
            destination: Some("deploy@prod.internal".to_owned()),
            stage: SshStage::Authentication,
            http: Some(SshHttp {
                url: "http://127.0.0.1:4123".to_owned(),
                password: "secret".to_owned(),
            }),
            prompt: Some(SshPrompt {
                id: "p1".to_owned(),
                text: "Password:".to_owned(),
                confirm: false,
            }),
            authenticating_elsewhere: Some(true),
            detail: "Waiting for auth".to_owned(),
            error: Some(SshError::HostKey),
        };

        let wire = serde_json::to_value(&item).unwrap();
        assert_eq!(wire["stage"], json!("authentication"));
        assert_eq!(wire["authenticatingElsewhere"], json!(true));
        assert_eq!(wire["error"], json!("host-key"));
        assert_eq!(serde_json::from_value::<SshItem>(wire).unwrap(), item);

        let name_cfg = SshNameConfig::from(&item.config);
        assert_eq!(ssh_name(&name_cfg), "prod.internal");

        let server_item = SshServerItem::from(&item);
        assert_eq!(ssh_server_state(&server_item), ServerState::Starting);

        // Verify all 9 SshError kebab-case encodings.
        for (variant, expected) in [
            (SshError::Connection, "connection"),
            (SshError::Input, "input"),
            (SshError::Platform, "platform"),
            (SshError::Version, "version"),
            (SshError::Install, "install"),
            (SshError::Service, "service"),
            (SshError::HostKey, "host-key"),
            (SshError::SshMissing, "ssh-missing"),
            (SshError::Unpublished, "unpublished"),
        ] {
            assert_eq!(serde_json::to_value(variant).unwrap(), json!(expected));
            assert_eq!(
                serde_json::from_value::<SshError>(json!(expected)).unwrap(),
                variant
            );
        }

        // Verify optional fields omit cleanly on SshStart and SshItem.
        let start = SshStart {
            id: "srv-1".to_owned(),
            target: "host".to_owned(),
            name: "Host".to_owned(),
            replace: None,
            background: Some(true),
        };
        let start_json = serde_json::to_value(&start).unwrap();
        assert!(start_json.get("replace").is_none());
        assert_eq!(start_json["background"], json!(true));
        assert_eq!(serde_json::from_value::<SshStart>(start_json).unwrap(), start);
    }

    #[test]
    fn ssh_ipc_spec_validates_state_and_all_five_methods() {
        let ipc = Ssh::ipc();
        assert_eq!(ipc.id, "ssh");
        assert_eq!(ipc.spec.id, "ssh");
        assert!(ipc.spec.events.is_empty());

        let state_codec = ipc.spec.state.as_ref().expect("state codec");
        let valid_state = json!({ "servers": [], "revision": 3 });
        assert_eq!(state_codec(valid_state.clone()).unwrap(), valid_state);
        assert!(state_codec(json!({ "servers": [] })).is_err());

        // `start`: input SshStart -> output number
        let start_spec = ipc.spec.methods.get("start").expect("start method");
        assert!(start_spec.has_input);
        assert!(
            (start_spec.input.as_ref().unwrap())(json!({
                "id": "1",
                "target": "dev",
                "name": "Dev"
            }))
            .is_ok()
        );
        assert!((start_spec.input.as_ref().unwrap())(json!({ "id": "1" })).is_err());
        assert_eq!((start_spec.output.as_ref().unwrap())(json!(7)).unwrap(), json!(7));
        assert!((start_spec.output.as_ref().unwrap())(json!("bad")).is_err());

        // `resolve`: input Id -> output NullOr(SshHttp)
        let resolve_spec = ipc.spec.methods.get("resolve").expect("resolve method");
        assert_eq!(
            (resolve_spec.output.as_ref().unwrap())(Value::Null).unwrap(),
            Value::Null
        );
        let http = json!({ "url": "http://127.0.0.1:9", "password": "pw" });
        assert_eq!(
            (resolve_spec.output.as_ref().unwrap())(http.clone()).unwrap(),
            http
        );
        assert!((resolve_spec.output.as_ref().unwrap())(json!({ "url": 123 })).is_err());

        // `respond`, `cancel`, `forget`
        let respond_spec = ipc.spec.methods.get("respond").expect("respond method");
        assert!(respond_spec.output.is_none());
        assert!(
            (respond_spec.input.as_ref().unwrap())(json!({
                "id": "1",
                "prompt": "p1",
                "value": "yes"
            }))
            .is_ok()
        );
        assert!(ipc.spec.methods.contains_key("cancel"));
        assert!(ipc.spec.methods.contains_key("forget"));
    }

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<BridgeListener>>>,
        reply: Mutex<Value>,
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
                    state: Some(json!({ "servers": [], "revision": 1 })),
                })
            })
        }

        fn call(
            &self,
            request: BridgeCallRequest,
            _signal: Option<AbortSignal>,
        ) -> BoxFuture<'static, Result<Value, String>> {
            let reply = if request.method == "start" {
                json!(2)
            } else {
                self.reply.lock().unwrap().clone()
            };
            Box::pin(async move { Ok(reply) })
        }
    }

    #[tokio::test]
    async fn ssh_ipc_works_with_ipc_clients_runtime() {
        let bridge = Arc::new(FakeBridge {
            listeners: Arc::new(Mutex::new(Vec::new())),
            reply: Mutex::new(Value::Null),
        });
        let ipcs = create_ipc_clients(Some(bridge.clone()));
        let token = Ssh::ipc();
        let _ = ipcs.client(&token);
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }

        let client = ipcs.client(&token).expect("ssh client available");
        assert_eq!(client.state(), Some(json!({ "servers": [], "revision": 1 })));

        let rev = client
            .call(
                "start",
                Some(json!({ "id": "s1", "target": "box", "name": "Box" })),
                None,
            )
            .await
            .unwrap();
        assert_eq!(rev, Some(json!(2)));

        let resolved = client
            .call("resolve", Some(json!({ "id": "s1" })), None)
            .await
            .unwrap();
        assert_eq!(resolved, Some(Value::Null));

        let cancelled = client
            .call("cancel", Some(json!({ "id": "s1" })), None)
            .await
            .unwrap();
        assert_eq!(cancelled, None);

        ipcs.dispose();
    }
}
