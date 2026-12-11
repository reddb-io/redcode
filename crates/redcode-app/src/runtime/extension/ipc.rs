//! 1:1 port of `packages/app/src/runtime/extension/ipc.ts`.

use crate::gui_extensions::sdk::bridge::{
    Bridge, BridgeCallRequest, BridgeMessage, BridgeUnsubscribe,
};
use crate::gui_extensions::sdk::{Ipc, IpcCallOptions, IpcSpec};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct ChangeCounters {
    available: usize,
    state: usize,
}

type EventListenerEntry = (u64, String, Arc<dyn Fn(Value) + Send + Sync>);

struct IpcStoreInner {
    available: HashMap<String, bool>,
    values: HashMap<String, Value>,
    generations: HashMap<String, usize>,
    specs: HashMap<String, IpcSpec>,
    listeners: HashMap<String, Vec<EventListenerEntry>>,
    next_listener_id: u64,
    subscribed: HashSet<String>,
    changes: HashMap<String, ChangeCounters>,
    stop: Option<BridgeUnsubscribe>,
}

impl IpcStoreInner {
    fn set_available(&mut self, id: &str, available: bool) {
        let was_available = self.available.get(id).copied().unwrap_or(false);
        if available && !was_available {
            let entry = self.generations.entry(id.to_string()).or_insert(0);
            *entry += 1;
        }
        self.available.insert(id.to_string(), available);
    }

    fn changes_of(&mut self, id: &str) -> &mut ChangeCounters {
        self.changes.entry(id.to_string()).or_default()
    }

    fn decode_state(&self, id: &str, value: Value) -> Value {
        if let Some(codec) = self.specs.get(id).and_then(|s| s.state.as_ref()) {
            codec(value).unwrap_or(Value::Null)
        } else {
            value
        }
    }
}

#[derive(Clone)]
pub struct IpcClientHandle {
    id: String,
    spec: IpcSpec,
    bridge: Arc<dyn Bridge>,
    inner: Arc<Mutex<IpcStoreInner>>,
}

impl IpcClientHandle {
    pub fn state(&self) -> Option<Value> {
        self.inner.lock().unwrap().values.get(&self.id).cloned()
    }

    pub async fn call(
        &self,
        method: &str,
        input: Option<Value>,
        options: Option<IpcCallOptions>,
    ) -> Result<Option<Value>, String> {
        let method_spec = self
            .spec
            .methods
            .get(method)
            .ok_or_else(|| format!("unknown IPC method: {method}"))?;

        let encoded = if let Some(ref input_codec) = method_spec.input {
            input_codec(input.unwrap_or(Value::Null))?
        } else if method_spec.has_input {
            input.unwrap_or(Value::Null)
        } else {
            Value::Null
        };

        let output = self
            .bridge
            .call(
                BridgeCallRequest {
                    ipc: self.id.clone(),
                    method: method.to_string(),
                    input: encoded,
                },
                options.and_then(|o| o.signal),
            )
            .await?;

        if let Some(ref output_codec) = method_spec.output {
            Ok(Some(output_codec(output)?))
        } else {
            Ok(None)
        }
    }

    pub fn on<F>(&self, name: &str, listener: F) -> impl FnOnce() + Send + 'static
    where
        F: Fn(Value) + Send + Sync + 'static,
    {
        let mut guard = self.inner.lock().unwrap();
        let listener_id = guard.next_listener_id;
        guard.next_listener_id += 1;
        guard
            .listeners
            .entry(self.id.clone())
            .or_default()
            .push((listener_id, name.to_string(), Arc::new(listener)));

        let inner = Arc::clone(&self.inner);
        let ipc_id = self.id.clone();
        move || {
            if let Some(list) = inner.lock().unwrap().listeners.get_mut(&ipc_id) {
                list.retain(|(id, _, _)| *id != listener_id);
            }
        }
    }
}

pub struct IpcClients {
    bridge: Option<Arc<dyn Bridge>>,
    inner: Arc<Mutex<IpcStoreInner>>,
}

impl IpcClients {
    fn subscribe(&self, bridge: &Arc<dyn Bridge>, token: &Ipc) {
        let before = {
            let mut guard = self.inner.lock().unwrap();
            if !guard.subscribed.insert(token.id.clone()) {
                return;
            }
            guard.specs.insert(token.id.clone(), token.spec.clone());
            let c = guard.changes_of(&token.id);
            (c.available, c.state)
        };

        let fut = bridge.subscribe(token.id.clone());
        let inner = Arc::clone(&self.inner);
        let token_id = token.id.clone();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                let Ok(result) = fut.await else {
                    return;
                };
                let mut guard = inner.lock().unwrap();
                let (after_avail, after_state) = {
                    let c = guard.changes_of(&token_id);
                    (c.available, c.state)
                };
                if after_avail == before.0 {
                    guard.set_available(&token_id, result.available);
                }
                if after_state == before.1
                    && let Some(raw_state) = result.state
                {
                    let decoded = guard.decode_state(&token_id, raw_state);
                    guard.values.insert(token_id, decoded);
                }
            });
        }
    }

    pub fn client(&self, token: &Ipc) -> Option<IpcClientHandle> {
        let bridge = self.bridge.as_ref()?;
        self.subscribe(bridge, token);

        let is_avail = self
            .inner
            .lock()
            .unwrap()
            .available
            .get(&token.id)
            .copied()
            .unwrap_or(false);
        if !is_avail {
            return None;
        }

        Some(IpcClientHandle {
            id: token.id.clone(),
            spec: token.spec.clone(),
            bridge: Arc::clone(bridge),
            inner: Arc::clone(&self.inner),
        })
    }

    /// How many times the Ipc became available; 0 until it first is.
    pub fn generation(&self, token: &Ipc) -> usize {
        self.inner
            .lock()
            .unwrap()
            .generations
            .get(&token.id)
            .copied()
            .unwrap_or(0)
    }

    pub fn typed(&self, token: &Ipc) -> Option<IpcClientHandle> {
        self.client(token)
    }

    /// Stops listening to the bridge. Call it when the owner of these clients goes away.
    pub fn dispose(&self) {
        let stop = self.inner.lock().unwrap().stop.take();
        if let Some(unsub) = stop {
            unsub();
        }
    }
}

/// Renderer-side clients for the Ipcs that extensions provide in the main process.
pub fn create_ipc_clients(bridge: Option<Arc<dyn Bridge>>) -> IpcClients {
    let inner = Arc::new(Mutex::new(IpcStoreInner {
        available: HashMap::new(),
        values: HashMap::new(),
        generations: HashMap::new(),
        specs: HashMap::new(),
        listeners: HashMap::new(),
        next_listener_id: 1,
        subscribed: HashSet::new(),
        changes: HashMap::new(),
        stop: None,
    }));

    if let Some(ref connected) = bridge {
        let inner_cb = Arc::clone(&inner);
        let unsub = connected.on(Box::new(move |message: &BridgeMessage| match message {
            BridgeMessage::State { ipc, state } => {
                let mut guard = inner_cb.lock().unwrap();
                if !guard.specs.contains_key(ipc) {
                    return;
                }
                guard.changes_of(ipc).state += 1;
                let decoded = guard.decode_state(ipc, state.clone());
                guard.values.insert(ipc.clone(), decoded);
            }
            BridgeMessage::Available { ipc, available } => {
                let mut guard = inner_cb.lock().unwrap();
                {
                    let c = guard.changes_of(ipc);
                    c.available += 1;
                    if !available {
                        c.state += 1;
                    }
                }
                guard.set_available(ipc, *available);
                if !available {
                    guard.values.remove(ipc);
                }
            }
            BridgeMessage::Event { ipc, name, data } => {
                let (decoded, matching) = {
                    let guard = inner_cb.lock().unwrap();
                    let decoded = if let Some(codec) = guard
                        .specs
                        .get(ipc)
                        .and_then(|s| s.events.get(name))
                    {
                        codec(data.clone()).unwrap_or_else(|_| data.clone())
                    } else {
                        data.clone()
                    };
                    let matching: Vec<Arc<dyn Fn(Value) + Send + Sync>> = guard
                        .listeners
                        .get(ipc)
                        .map(|list| {
                            list.iter()
                                .filter(|(_, ev_name, _)| ev_name == name)
                                .map(|(_, _, cb)| Arc::clone(cb))
                                .collect()
                        })
                        .unwrap_or_default();
                    (decoded, matching)
                };
                for cb in matching {
                    cb(decoded.clone());
                }
            }
            BridgeMessage::Extensions { .. } | BridgeMessage::MenubarItems { .. } => {}
        }));
        inner.lock().unwrap().stop = Some(unsub);
    }

    IpcClients { bridge, inner }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::bridge::{BoxFuture, BridgeListener, SubscribeReply};
    use crate::gui_extensions::sdk::{AbortSignal, IpcMethodSpec};
    use serde_json::json;
    use std::collections::BTreeMap;
    use tokio::sync::oneshot;

    type RecordedCall = (String, Value, Option<AbortSignal>);

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<(u64, BridgeListener)>>>,
        next_id: Mutex<u64>,
        reply_rx: Mutex<Option<oneshot::Receiver<SubscribeReply>>>,
        calls: Arc<Mutex<Vec<RecordedCall>>>,
        call_reply: Option<Value>,
    }

    impl FakeBridge {
        fn new(call_reply: Option<Value>) -> (Arc<Self>, oneshot::Sender<SubscribeReply>) {
            let (tx, rx) = oneshot::channel();
            let bridge = Arc::new(Self {
                listeners: Arc::new(Mutex::new(Vec::new())),
                next_id: Mutex::new(1),
                reply_rx: Mutex::new(Some(rx)),
                calls: Arc::new(Mutex::new(Vec::new())),
                call_reply,
            });
            (bridge, tx)
        }

        fn emit(&self, message: BridgeMessage) {
            let guard = self.listeners.lock().unwrap();
            for (_, listener) in guard.iter() {
                listener(&message);
            }
        }
    }

    impl Bridge for FakeBridge {
        fn on(&self, listener: BridgeListener) -> BridgeUnsubscribe {
            let mut next = self.next_id.lock().unwrap();
            let id = *next;
            *next += 1;
            self.listeners.lock().unwrap().push((id, listener));
            let listeners = Arc::clone(&self.listeners);
            Box::new(move || {
                listeners.lock().unwrap().retain(|(entry_id, _)| *entry_id != id);
            })
        }

        fn subscribe(&self, _ipc: String) -> BoxFuture<'static, Result<SubscribeReply, String>> {
            let rx = self.reply_rx.lock().unwrap().take();
            Box::pin(async move {
                match rx {
                    Some(rx) => rx.await.map_err(|_| "canceled".to_string()),
                    None => Err("already subscribed".to_string()),
                }
            })
        }

        fn call(
            &self,
            request: BridgeCallRequest,
            signal: Option<AbortSignal>,
        ) -> BoxFuture<'static, Result<Value, String>> {
            self.calls
                .lock()
                .unwrap()
                .push((request.method, request.input, signal));
            let reply = self.call_reply.clone();
            Box::pin(async move {
                reply.ok_or_else(|| "no calls in this test".to_string())
            })
        }
    }

    #[tokio::test]
    async fn subscribe_reply_older_than_live_event_keeps_events_data() {
        let token = Ipc {
            id: "fixture".to_string(),
            spec: IpcSpec {
                id: "fixture".to_string(),
                ..Default::default()
            },
        };

        let cases = [
            (
                "the Ipc appearing",
                BridgeMessage::Available {
                    ipc: "fixture".to_string(),
                    available: true,
                },
                SubscribeReply {
                    available: false,
                    state: None,
                },
                true,
                None,
            ),
            (
                "the Ipc going away",
                BridgeMessage::Available {
                    ipc: "fixture".to_string(),
                    available: false,
                },
                SubscribeReply {
                    available: true,
                    state: Some(json!({ "count": 1 })),
                },
                false,
                None,
            ),
            (
                "a state push",
                BridgeMessage::State {
                    ipc: "fixture".to_string(),
                    state: json!({ "count": 2 }),
                },
                SubscribeReply {
                    available: true,
                    state: Some(json!({ "count": 1 })),
                },
                true,
                Some(json!({ "count": 2 })),
            ),
        ];

        for (label, event, reply, expected_avail, expected_state) in cases {
            let (bridge, tx) = FakeBridge::new(None);
            let ipcs = create_ipc_clients(Some(bridge.clone()));
            assert!(ipcs.client(&token).is_none(), "case: {label}");
            bridge.emit(event);
            tx.send(reply).unwrap();
            tokio::task::yield_now().await;
            tokio::task::yield_now().await;

            let client = ipcs.client(&token);
            assert_eq!(client.is_some(), expected_avail, "case: {label}");
            assert_eq!(
                client.as_ref().and_then(IpcClientHandle::state),
                expected_state,
                "case: {label}"
            );
            ipcs.dispose();
        }
    }

    #[tokio::test]
    async fn no_input_methods_pass_abort_signal_to_bridge() {
        let (bridge, _tx) = FakeBridge::new(Some(json!("reply")));
        let signal = AbortSignal::new();

        let string_codec = Arc::new(|v: Value| {
            if v.is_string() {
                Ok(v)
            } else {
                Err("expected string".to_string())
            }
        });
        let mut methods = BTreeMap::new();
        methods.insert(
            "info".to_string(),
            IpcMethodSpec {
                has_input: false,
                input: None,
                output: Some(string_codec.clone()),
            },
        );
        methods.insert(
            "echo".to_string(),
            IpcMethodSpec {
                has_input: true,
                input: Some(string_codec.clone()),
                output: Some(string_codec),
            },
        );
        let token = Ipc {
            id: "fixture".to_string(),
            spec: IpcSpec {
                id: "fixture".to_string(),
                state: None,
                methods,
                events: BTreeMap::new(),
            },
        };

        let ipcs = create_ipc_clients(Some(bridge.clone()));
        assert!(ipcs.typed(&token).is_none());
        bridge.emit(BridgeMessage::Available {
            ipc: "fixture".to_string(),
            available: true,
        });
        let client = ipcs.typed(&token).expect("available client");

        assert_eq!(
            client
                .call(
                    "info",
                    None,
                    Some(IpcCallOptions {
                        signal: Some(signal.clone())
                    })
                )
                .await
                .unwrap(),
            Some(json!("reply"))
        );
        assert_eq!(
            client
                .call(
                    "echo",
                    Some(json!("input")),
                    Some(IpcCallOptions {
                        signal: Some(signal.clone())
                    })
                )
                .await
                .unwrap(),
            Some(json!("reply"))
        );

        let recorded = bridge.calls.lock().unwrap();
        assert_eq!(recorded.len(), 2);
        assert_eq!(recorded[0].0, "info");
        assert_eq!(recorded[0].1, Value::Null);
        assert!(recorded[0].2.is_some());
        assert_eq!(recorded[1].0, "echo");
        assert_eq!(recorded[1].1, json!("input"));
        assert!(recorded[1].2.is_some());

        ipcs.dispose();
    }
}
