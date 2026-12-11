//! 1:1 port of `packages/gui-extensions/src/wsl/contract.ts`.

use crate::gui_extensions::sdk::{CodecFn, Ipc, IpcMethodSpec, IpcSpec};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::{Arc, LazyLock};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslServerConfig {
    pub id: String,
    pub distro: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WslServerRuntime {
    Starting,
    Ready {
        url: String,
        password: Option<String>,
    },
    Failed {
        message: String,
    },
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WslJob {
    Runtime {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    Distros {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    InstallWsl {
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    InstallDistro {
        distro: String,
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    ProbeAddable {
        distros: Vec<String>,
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
    InstallOpencode {
        distro: String,
        #[serde(rename = "startedAt")]
        started_at: u64,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslRuntimeCheck {
    pub available: bool,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslInstalledDistro {
    pub name: String,
    pub version: Option<i32>,
    pub is_default: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslOnlineDistro {
    pub name: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslDistroProbe {
    pub name: String,
    pub can_execute: bool,
    pub has_bash: bool,
    pub has_curl: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslOpencodeCheck {
    pub distro: String,
    pub resolved_path: Option<String>,
    pub version: Option<String>,
    pub expected_version: Option<String>,
    pub matches_desktop: Option<bool>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslServerItem {
    pub config: WslServerConfig,
    pub runtime: WslServerRuntime,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WslServersState {
    pub runtime: Option<WslRuntimeCheck>,
    pub installed: Vec<WslInstalledDistro>,
    pub online: Vec<WslOnlineDistro>,
    pub distro_probes: BTreeMap<String, WslDistroProbe>,
    pub opencode_checks: BTreeMap<String, WslOpencodeCheck>,
    pub pending_restart: bool,
    pub servers: Vec<WslServerItem>,
    pub job: Option<WslJob>,
}

/// Input payload `{ name }` for `installDistro` and `installOpencode` (`Schema.NonEmptyString`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslNameInput {
    pub name: String,
}

/// Input payload `{ id }` for `removeServer` and `startServer` (`Schema.NonEmptyString`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslIdInput {
    pub id: String,
}

/// Input payload `{ distros }` for `probeAddable` (`Schema.Array(Schema.NonEmptyString)`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslProbeAddableInput {
    pub distros: Vec<String>,
}

/// Input payload `{ distro }` for `addServer` (`Schema.NonEmptyString`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WslAddServerInput {
    pub distro: String,
}

/// IPC contract identifier matching `Wsl` in `packages/gui-extensions/src/wsl/contract.ts`.
pub const WSL_IPC_ID: &str = "wsl";

fn json_codec<T>() -> CodecFn
where
    T: serde::de::DeserializeOwned + Serialize,
{
    Arc::new(|value: Value| {
        let decoded: T = serde_json::from_value(value).map_err(|err| err.to_string())?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

fn validated_json_codec<T, F>(validate: F) -> CodecFn
where
    T: serde::de::DeserializeOwned + Serialize,
    F: Fn(&T) -> Result<(), String> + Send + Sync + 'static,
{
    Arc::new(move |value: Value| {
        let decoded: T = serde_json::from_value(value).map_err(|err| err.to_string())?;
        validate(&decoded)?;
        serde_json::to_value(decoded).map_err(|err| err.to_string())
    })
}

/// Built [`Ipc`] token matching `export const Wsl = Ipc.define(...)` in `wsl/contract.ts`.
pub static WSL_IPC: LazyLock<Ipc> = LazyLock::new(|| {
    let name_codec = validated_json_codec::<WslNameInput, _>(|input| {
        if input.name.is_empty() {
            return Err("name must be a non-empty string".to_owned());
        }
        Ok(())
    });
    let id_codec = validated_json_codec::<WslIdInput, _>(|input| {
        if input.id.is_empty() {
            return Err("id must be a non-empty string".to_owned());
        }
        Ok(())
    });
    let probe_addable_codec = validated_json_codec::<WslProbeAddableInput, _>(|input| {
        if input.distros.iter().any(String::is_empty) {
            return Err("distros entries must be non-empty strings".to_owned());
        }
        Ok(())
    });
    let add_server_codec = validated_json_codec::<WslAddServerInput, _>(|input| {
        if input.distro.is_empty() {
            return Err("distro must be a non-empty string".to_owned());
        }
        Ok(())
    });

    let mut methods = BTreeMap::new();
    methods.insert("probeRuntime".to_owned(), IpcMethodSpec::default());
    methods.insert("refreshDistros".to_owned(), IpcMethodSpec::default());
    methods.insert("installWsl".to_owned(), IpcMethodSpec::default());
    methods.insert(
        "installDistro".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(Arc::clone(&name_codec)),
            output: None,
        },
    );
    methods.insert(
        "probeAddable".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(probe_addable_codec),
            output: None,
        },
    );
    methods.insert(
        "installOpencode".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(name_codec),
            output: None,
        },
    );
    methods.insert(
        "addServer".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(add_server_codec),
            output: Some(json_codec::<WslServerConfig>()),
        },
    );
    methods.insert(
        "removeServer".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(Arc::clone(&id_codec)),
            output: None,
        },
    );
    methods.insert(
        "startServer".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(id_codec),
            output: None,
        },
    );

    Ipc::define(IpcSpec {
        id: WSL_IPC_ID.to_owned(),
        state: Some(json_codec::<WslServersState>()),
        methods,
        events: BTreeMap::new(),
    })
});

/// WSL runtime, distros, and the OpenCode servers the main process runs inside them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wsl;

impl Wsl {
    /// IPC channel identifier (`"wsl"`).
    pub const ID: &'static str = WSL_IPC_ID;

    /// Returns the runtime [`Ipc`] token with validated codecs for state and every method.
    pub fn ipc() -> Ipc {
        WSL_IPC.clone()
    }

    /// Returns a clone of the underlying [`IpcSpec`].
    pub fn spec() -> IpcSpec {
        WSL_IPC.spec.clone()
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
    fn wsl_types_round_trip_wire_format() {
        let mut distro_probes = BTreeMap::new();
        distro_probes.insert(
            "Ubuntu-24.04".to_owned(),
            WslDistroProbe {
                name: "Ubuntu-24.04".to_owned(),
                can_execute: true,
                has_bash: true,
                has_curl: true,
                error: None,
            },
        );
        let mut opencode_checks = BTreeMap::new();
        opencode_checks.insert(
            "Ubuntu-24.04".to_owned(),
            WslOpencodeCheck {
                distro: "Ubuntu-24.04".to_owned(),
                resolved_path: Some("/usr/local/bin/redcode".to_owned()),
                version: Some("1.2.3".to_owned()),
                expected_version: Some("1.2.3".to_owned()),
                matches_desktop: Some(true),
                error: None,
            },
        );

        let state = WslServersState {
            runtime: Some(WslRuntimeCheck {
                available: true,
                version: Some("2.2.4".to_owned()),
                error: None,
            }),
            installed: vec![WslInstalledDistro {
                name: "Ubuntu-24.04".to_owned(),
                version: Some(2),
                is_default: true,
            }],
            online: vec![WslOnlineDistro {
                name: "Debian".to_owned(),
                label: "Debian GNU/Linux".to_owned(),
            }],
            distro_probes,
            opencode_checks,
            pending_restart: false,
            servers: vec![
                WslServerItem {
                    config: WslServerConfig {
                        id: "wsl:Ubuntu-24.04".to_owned(),
                        distro: "Ubuntu-24.04".to_owned(),
                    },
                    runtime: WslServerRuntime::Ready {
                        url: "http://127.0.0.1:4096".to_owned(),
                        password: Some("secret".to_owned()),
                    },
                },
                WslServerItem {
                    config: WslServerConfig {
                        id: "wsl:Debian".to_owned(),
                        distro: "Debian".to_owned(),
                    },
                    runtime: WslServerRuntime::Failed {
                        message: "failed to boot".to_owned(),
                    },
                },
            ],
            job: Some(WslJob::ProbeAddable {
                distros: vec!["Ubuntu-24.04".to_owned()],
                started_at: 1_700_000_000,
            }),
        };

        let wire = serde_json::to_value(&state).unwrap();
        assert_eq!(wire["pendingRestart"], json!(false));
        assert_eq!(wire["installed"][0]["isDefault"], json!(true));
        assert_eq!(wire["distroProbes"]["Ubuntu-24.04"]["canExecute"], json!(true));
        assert_eq!(
            wire["opencodeChecks"]["Ubuntu-24.04"]["matchesDesktop"],
            json!(true)
        );
        assert_eq!(wire["servers"][0]["runtime"]["kind"], json!("ready"));
        assert_eq!(wire["servers"][1]["runtime"]["kind"], json!("failed"));
        assert_eq!(wire["job"]["kind"], json!("probe-addable"));
        assert_eq!(wire["job"]["startedAt"], json!(1_700_000_000));
        assert_eq!(
            serde_json::from_value::<WslServersState>(wire).unwrap(),
            state
        );

        // Verify all WslJob kebab-case kind encodings.
        for (job, expected_kind) in [
            (WslJob::Runtime { started_at: 1 }, "runtime"),
            (WslJob::Distros { started_at: 2 }, "distros"),
            (WslJob::InstallWsl { started_at: 3 }, "install-wsl"),
            (
                WslJob::InstallDistro {
                    distro: "Debian".to_owned(),
                    started_at: 4,
                },
                "install-distro",
            ),
            (
                WslJob::ProbeAddable {
                    distros: vec!["Ubuntu".to_owned()],
                    started_at: 5,
                },
                "probe-addable",
            ),
            (
                WslJob::InstallOpencode {
                    distro: "Ubuntu".to_owned(),
                    started_at: 6,
                },
                "install-opencode",
            ),
        ] {
            let encoded = serde_json::to_value(&job).unwrap();
            assert_eq!(encoded["kind"], json!(expected_kind));
            assert_eq!(serde_json::from_value::<WslJob>(encoded).unwrap(), job);
        }
    }

    #[test]
    fn wsl_ipc_spec_validates_state_and_all_nine_methods() {
        assert_eq!(Wsl::ID, "wsl");
        let ipc = Wsl::ipc();
        assert_eq!(ipc.id, "wsl");
        assert_eq!(ipc.spec.id, "wsl");
        assert!(ipc.spec.events.is_empty());
        assert_eq!(ipc.spec.methods.len(), 9);

        let state_codec = ipc.spec.state.as_ref().expect("state codec");
        let default_state_wire = serde_json::to_value(WslServersState::default()).unwrap();
        assert_eq!(
            state_codec(default_state_wire.clone()).unwrap(),
            default_state_wire
        );
        assert!(state_codec(json!({ "pendingRestart": "nope" })).is_err());

        for no_arg in ["probeRuntime", "refreshDistros", "installWsl"] {
            let spec = ipc.spec.methods.get(no_arg).expect(no_arg);
            assert!(!spec.has_input);
            assert!(spec.input.is_none());
            assert!(spec.output.is_none());
        }

        for name_method in ["installDistro", "installOpencode"] {
            let spec = ipc.spec.methods.get(name_method).expect(name_method);
            let codec = spec.input.as_ref().expect("input codec");
            assert!(codec(json!({ "name": "Ubuntu" })).is_ok());
            assert!(codec(json!({ "name": "" })).is_err());
            assert!(codec(json!({})).is_err());
            assert!(spec.output.is_none());
        }

        for id_method in ["removeServer", "startServer"] {
            let spec = ipc.spec.methods.get(id_method).expect(id_method);
            let codec = spec.input.as_ref().expect("input codec");
            assert!(codec(json!({ "id": "wsl:Ubuntu" })).is_ok());
            assert!(codec(json!({ "id": "" })).is_err());
            assert!(spec.output.is_none());
        }

        let probe_addable = ipc.spec.methods.get("probeAddable").expect("probeAddable");
        let probe_codec = probe_addable.input.as_ref().expect("input codec");
        assert!(probe_codec(json!({ "distros": ["Ubuntu", "Debian"] })).is_ok());
        assert!(probe_codec(json!({ "distros": [] })).is_ok());
        assert!(probe_codec(json!({ "distros": ["Ubuntu", ""] })).is_err());
        assert!(probe_addable.output.is_none());

        let add_server = ipc.spec.methods.get("addServer").expect("addServer");
        let add_in = add_server.input.as_ref().expect("addServer input");
        let add_out = add_server.output.as_ref().expect("addServer output");
        assert!(add_in(json!({ "distro": "Ubuntu" })).is_ok());
        assert!(add_in(json!({ "distro": "" })).is_err());
        assert_eq!(
            add_out(json!({ "id": "wsl:Ubuntu", "distro": "Ubuntu" })).unwrap(),
            json!({ "id": "wsl:Ubuntu", "distro": "Ubuntu" })
        );
        assert!(add_out(json!({ "id": "wsl:Ubuntu" })).is_err());

        assert_eq!(Wsl::spec().id, "wsl");
    }

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<BridgeListener>>>,
        calls: Arc<Mutex<Vec<(String, Value)>>>,
    }

    impl Bridge for FakeBridge {
        fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe {
            self.listeners.lock().unwrap().push(listener);
            Box::new(|| {})
        }

        fn subscribe(&self, _ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>> {
            let state = serde_json::to_value(WslServersState::default()).unwrap();
            Box::pin(async move {
                Ok(SubscribeReply {
                    available: true,
                    state: Some(state),
                })
            })
        }

        fn call(
            &self,
            request: BridgeCallRequest,
            _signal: Option<AbortSignal>,
        ) -> BoxFuture<'static, Result<Value, String>> {
            self.calls
                .lock()
                .unwrap()
                .push((request.method.clone(), request.input.clone()));
            let reply = if request.method == "addServer" {
                let distro = request.input["distro"].as_str().unwrap_or("");
                json!({ "id": format!("wsl:{distro}"), "distro": distro })
            } else {
                Value::Null
            };
            Box::pin(async move { Ok(reply) })
        }
    }

    #[tokio::test]
    async fn wsl_ipc_works_with_ipc_clients_runtime() {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let bridge = Arc::new(FakeBridge {
            listeners: Arc::new(Mutex::new(Vec::new())),
            calls: Arc::clone(&calls),
        });
        let ipcs = create_ipc_clients(Some(bridge));
        let token = Wsl::ipc();
        let _ = ipcs.client(&token);
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }

        let client = ipcs.client(&token).expect("wsl client available");
        assert!(client.state().is_some());

        assert_eq!(client.call("probeRuntime", None, None).await.unwrap(), None);
        assert_eq!(
            client
                .call("probeAddable", Some(json!({ "distros": ["Ubuntu"] })), None)
                .await
                .unwrap(),
            None
        );
        assert_eq!(
            client
                .call("addServer", Some(json!({ "distro": "Ubuntu" })), None)
                .await
                .unwrap(),
            Some(json!({ "id": "wsl:Ubuntu", "distro": "Ubuntu" }))
        );
        assert!(
            client
                .call("addServer", Some(json!({ "distro": "" })), None)
                .await
                .is_err()
        );
        assert_eq!(calls.lock().unwrap().len(), 3);

        ipcs.dispose();
    }
}
