//! 1:1 port of `packages/app/src/runtime/extension/installed.ts`.

use crate::gui_extensions::sdk::bridge::{
    Bridge, BridgeMessage, BridgeUnsubscribe, EnableState, Installed,
};
use crate::runtime::extension::host_apis::{has_owner, on_cleanup};
use std::sync::{Arc, Mutex};

struct InstalledState {
    list: Option<Vec<Installed>>,
    initial: Option<Vec<EnableState>>,
    // A pushed list is newer than the initial reply, so a reply that arrives after one is dropped.
    pushed: usize,
    stop: Option<BridgeUnsubscribe>,
}

/// Saved enable preferences and manager metadata; activation and blocked-dependency status belong to the host.
#[derive(Clone)]
pub struct InstalledExtensions {
    inner: Arc<Mutex<InstalledState>>,
}

impl InstalledExtensions {
    /// Known enable-state rows from the latest installed list or preload `initial` snapshot,
    /// or `None` while still unknown.
    pub fn enable_state(&self) -> Option<Vec<EnableState>> {
        let guard = self.inner.lock().unwrap();
        if let Some(ref list) = guard.list {
            return Some(
                list.iter()
                    .map(|item| EnableState {
                        id: item.id.clone(),
                        enabled: item.enabled,
                    })
                    .collect(),
            );
        }
        guard.initial.clone()
    }

    /// Full metadata list of installed extensions (empty until loaded or pushed).
    pub fn list(&self) -> Vec<Installed> {
        self.inner
            .lock()
            .unwrap()
            .list
            .clone()
            .unwrap_or_default()
    }

    /// Unsubscribes from bridge updates. Idempotent.
    pub fn dispose(&self) {
        let stop = self.inner.lock().unwrap().stop.take();
        if let Some(unsub) = stop {
            unsub();
        }
    }
}

/// Saved enable preferences and manager metadata; activation and blocked-dependency status belong to the host.
pub fn create_installed(bridge: Option<Arc<dyn Bridge>>) -> InstalledExtensions {
    let Some(bridge) = bridge else {
        return InstalledExtensions {
            inner: Arc::new(Mutex::new(InstalledState {
                list: None,
                initial: Some(Vec::new()),
                pushed: 0,
                stop: None,
            })),
        };
    };

    let inner = Arc::new(Mutex::new(InstalledState {
        list: None,
        initial: None,
        pushed: 0,
        stop: None,
    }));

    if let Some(manager) = bridge.manager() {
        if let Some(initial_fut) = manager.initial()
            && let Ok(rt) = tokio::runtime::Handle::try_current()
        {
            let inner_initial = Arc::clone(&inner);
            rt.spawn(async move {
                if let Ok(Some(rows)) = initial_fut.await {
                    inner_initial.lock().unwrap().initial = Some(rows);
                }
            });
        }

        // Metadata still loads for settings and failure reporting. Activation can use known preload rows before it arrives.
        let seen = inner.lock().unwrap().pushed;
        let list_fut = manager.list();
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let inner_list = Arc::clone(&inner);
            rt.spawn(async move {
                if let Ok(list) = list_fut.await {
                    let mut guard = inner_list.lock().unwrap();
                    if guard.pushed == seen {
                        guard.list = Some(list);
                    }
                }
            });
        }
    }

    let inner_cb = Arc::clone(&inner);
    let unsub = bridge.on(Box::new(move |message: &BridgeMessage| {
        if let BridgeMessage::Extensions { list } = message {
            let mut guard = inner_cb.lock().unwrap();
            guard.pushed += 1;
            guard.list = Some(list.clone());
        }
    }));
    inner.lock().unwrap().stop = Some(unsub);

    let installed = InstalledExtensions { inner };
    if has_owner() {
        let cleanup_handle = installed.clone();
        on_cleanup(move || cleanup_handle.dispose());
    }
    installed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::AbortSignal;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, BridgeCallRequest, BridgeInstallSource, BridgeListener, BridgeManager,
        BridgeMenubarItem, InitialEnableStateFuture, SubscribeReply,
    };
    use crate::runtime::extension::host_apis::create_root;
    use serde_json::Value;
    use tokio::sync::oneshot;

    type InitialPayload = Result<Option<Vec<EnableState>>, String>;
    type ListPayload = Result<Vec<Installed>, String>;
    type InitialSender = oneshot::Sender<InitialPayload>;
    type InitialReceiver = oneshot::Receiver<InitialPayload>;
    type ListSender = oneshot::Sender<ListPayload>;
    type ListReceiver = oneshot::Receiver<ListPayload>;

    struct FakeManager {
        initial_rx: Mutex<Option<InitialReceiver>>,
        list_rx: Mutex<Option<ListReceiver>>,
    }

    impl BridgeManager for FakeManager {
        fn initial(&self) -> Option<InitialEnableStateFuture> {
            let rx = self.initial_rx.lock().unwrap().take()?;
            Some(Box::pin(async move {
                rx.await.unwrap_or_else(|_| Err("canceled".to_owned()))
            }))
        }

        fn list(&self) -> BoxFuture<'static, Result<Vec<Installed>, String>> {
            let rx = self.list_rx.lock().unwrap().take();
            Box::pin(async move {
                match rx {
                    Some(rx) => rx.await.unwrap_or_else(|_| Err("canceled".to_owned())),
                    None => Ok(Vec::new()),
                }
            })
        }

        fn enable(&self, _id: String) -> BoxFuture<'static, Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn disable(&self, _id: String) -> BoxFuture<'static, Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn reload(&self, _id: String) -> BoxFuture<'static, Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn install(&self, _source: BridgeInstallSource) -> BoxFuture<'static, Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn remove(&self, _id: String) -> BoxFuture<'static, Result<(), String>> {
            Box::pin(async { Ok(()) })
        }

        fn source(&self, _id: String) -> BoxFuture<'static, Result<String, String>> {
            Box::pin(async { Ok(String::new()) })
        }

        fn asset(&self, _id: &str, _path: &str) -> String {
            String::new()
        }
    }

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<(u64, BridgeListener)>>>,
        next_id: Mutex<u64>,
        manager: FakeManager,
    }

    impl FakeBridge {
        fn new(with_initial: bool) -> (Arc<Self>, Option<InitialSender>, ListSender) {
            let (initial_tx, initial_rx) = if with_initial {
                let (tx, rx) = oneshot::channel();
                (Some(tx), Some(rx))
            } else {
                (None, None)
            };
            let (list_tx, list_rx) = oneshot::channel();
            let bridge = Arc::new(Self {
                listeners: Arc::new(Mutex::new(Vec::new())),
                next_id: Mutex::new(1),
                manager: FakeManager {
                    initial_rx: Mutex::new(initial_rx),
                    list_rx: Mutex::new(Some(list_rx)),
                },
            });
            (bridge, initial_tx, list_tx)
        }

        fn emit(&self, message: BridgeMessage) {
            let guard = self.listeners.lock().unwrap();
            for (_, listener) in guard.iter() {
                listener(&message);
            }
        }

        fn listener_count(&self) -> usize {
            self.listeners.lock().unwrap().len()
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
            Box::pin(async { Err("no calls in this test".to_owned()) })
        }

        fn manager(&self) -> Option<&dyn BridgeManager> {
            Some(&self.manager)
        }
    }

    fn fixture_extension(enabled: bool) -> Installed {
        Installed {
            id: "fixture".to_owned(),
            name: "Fixture".to_owned(),
            version: "1.0.0".to_owned(),
            builtin: true,
            enabled,
            revision: None,
            error: None,
        }
    }

    /// 1:1 port of `packages/app/test-browser/extension-installed.test.ts`.
    #[tokio::test]
    async fn a_list_main_pushes_while_the_initial_list_is_pending_wins_over_the_older_reply() {
        let (bridge, _initial_tx, list_tx) = FakeBridge::new(false);

        let (installed, dispose) = create_root(|dispose| {
            let installed = create_installed(Some(Arc::clone(&bridge) as Arc<dyn Bridge>));
            (installed, dispose)
        });

        assert_eq!(bridge.listener_count(), 1);

        // Another window disabled the extension before this window's initial list arrived.
        bridge.emit(BridgeMessage::Extensions {
            list: vec![fixture_extension(false)],
        });
        list_tx.send(Ok(vec![fixture_extension(true)])).unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        let known = installed.enable_state().is_some();
        let enabled: Vec<bool> = installed.list().into_iter().map(|item| item.enabled).collect();
        assert!(known);
        assert_eq!(enabled, vec![false]);

        dispose.dispose();
        assert_eq!(bridge.listener_count(), 0);
    }

    #[tokio::test]
    async fn without_bridge_exposes_known_empty_enable_state_and_empty_list() {
        let installed = create_installed(None);
        assert_eq!(installed.enable_state(), Some(Vec::new()));
        assert!(installed.list().is_empty());
        installed.dispose();
    }

    #[tokio::test]
    async fn uses_preload_initial_rows_before_metadata_list_arrives_and_ignores_other_messages() {
        let (bridge, initial_tx, list_tx) = FakeBridge::new(true);
        let installed = create_installed(Some(Arc::clone(&bridge) as Arc<dyn Bridge>));

        assert_eq!(installed.enable_state(), None);
        assert!(installed.list().is_empty());

        // Non-extensions messages do not perturb pushed counter or state.
        bridge.emit(BridgeMessage::MenubarItems {
            items: vec![BridgeMenubarItem {
                menu: "File".to_owned(),
                id: "fixture.item".to_owned(),
                label: "Fixture".to_owned(),
                after: None,
                enabled: true,
            }],
        });

        initial_tx
            .unwrap()
            .send(Ok(Some(vec![EnableState {
                id: "fixture".to_owned(),
                enabled: false,
            }])))
            .unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        assert_eq!(
            installed.enable_state(),
            Some(vec![EnableState {
                id: "fixture".to_owned(),
                enabled: false,
            }])
        );
        assert!(installed.list().is_empty());

        // Now full list arrives without any intervening push -> updates both list and enableState.
        list_tx.send(Ok(vec![fixture_extension(true)])).unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        assert_eq!(installed.list(), vec![fixture_extension(true)]);
        assert_eq!(
            installed.enable_state(),
            Some(vec![EnableState {
                id: "fixture".to_owned(),
                enabled: true,
            }])
        );

        installed.dispose();
        assert_eq!(bridge.listener_count(), 0);
    }

    #[tokio::test]
    async fn swallows_initial_rejection_and_waits_for_list() {
        let (bridge, initial_tx, list_tx) = FakeBridge::new(true);
        let installed = create_installed(Some(Arc::clone(&bridge) as Arc<dyn Bridge>));

        initial_tx
            .unwrap()
            .send(Err("preload failed".to_owned()))
            .unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        assert_eq!(installed.enable_state(), None);
        assert!(installed.list().is_empty());

        list_tx.send(Ok(vec![fixture_extension(false)])).unwrap();
        tokio::task::yield_now().await;
        tokio::task::yield_now().await;

        assert_eq!(
            installed.enable_state(),
            Some(vec![EnableState {
                id: "fixture".to_owned(),
                enabled: false,
            }])
        );
        installed.dispose();
    }
}
