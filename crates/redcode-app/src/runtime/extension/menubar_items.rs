//! 1:1 port of `packages/app/src/runtime/extension/menubar-items.ts`.

use crate::gui_extensions::sdk::bridge::{
    Bridge, BridgeMenubarItem, BridgeMessage, BridgeUnsubscribe,
};
use crate::runtime::extension::host_apis::{has_owner, on_cleanup};
use std::sync::{Arc, Mutex};

struct MenubarItemsState {
    items: Vec<BridgeMenubarItem>,
    stop: Option<BridgeUnsubscribe>,
}

/// MenubarItem contributions from main extensions, for the in-app menu on Windows and Linux.
#[derive(Clone)]
pub struct MenubarItems {
    bridge: Option<Arc<dyn Bridge>>,
    inner: Arc<Mutex<MenubarItemsState>>,
}

impl MenubarItems {
    pub fn items(&self) -> Vec<BridgeMenubarItem> {
        self.inner.lock().unwrap().items.clone()
    }

    pub fn run(&self, id: &str) {
        if let Some(ref bridge) = self.bridge {
            bridge.run_menubar_item(id);
        }
    }

    /// Unsubscribes from bridge updates. Idempotent.
    pub fn dispose(&self) {
        let stop = self.inner.lock().unwrap().stop.take();
        if let Some(unsub) = stop {
            unsub();
        }
    }
}

/// MenubarItem contributions from main extensions, for the in-app menu on Windows and Linux.
pub fn create_menubar_items(bridge: Option<Arc<dyn Bridge>>) -> MenubarItems {
    let inner = Arc::new(Mutex::new(MenubarItemsState {
        items: Vec::new(),
        stop: None,
    }));

    if let Some(ref connected) = bridge {
        let inner_cb = Arc::clone(&inner);
        let unsub = connected.on(Box::new(move |message: &BridgeMessage| {
            if let BridgeMessage::MenubarItems { items } = message {
                inner_cb.lock().unwrap().items = items.clone();
            }
        }));
        inner.lock().unwrap().stop = Some(unsub);
    }

    let handle = MenubarItems { bridge, inner };
    if has_owner() {
        let cleanup_handle = handle.clone();
        on_cleanup(move || cleanup_handle.dispose());
    }
    handle
}

/// Headless provider matching `MenubarItemsProvider` in `menubar-items.ts`.
#[derive(Clone, Default)]
pub struct MenubarItemsProvider {
    value: Option<MenubarItems>,
}

impl MenubarItemsProvider {
    pub fn new(value: Option<MenubarItems>) -> Self {
        Self { value }
    }

    pub fn value(&self) -> Option<MenubarItems> {
        self.value.clone()
    }
}

/// Reads the menubar items context (`useMenubarItems`).
pub fn use_menubar_items(provider: Option<&MenubarItemsProvider>) -> Option<MenubarItems> {
    provider.and_then(MenubarItemsProvider::value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui_extensions::sdk::AbortSignal;
    use crate::gui_extensions::sdk::bridge::{
        BoxFuture, BridgeCallRequest, BridgeListener, SubscribeReply,
    };
    use crate::runtime::extension::host_apis::create_root;
    use serde_json::Value;

    struct FakeBridge {
        listeners: Arc<Mutex<Vec<(u64, BridgeListener)>>>,
        next_id: Mutex<u64>,
        ran: Arc<Mutex<Vec<String>>>,
    }

    impl FakeBridge {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                listeners: Arc::new(Mutex::new(Vec::new())),
                next_id: Mutex::new(1),
                ran: Arc::new(Mutex::new(Vec::new())),
            })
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

        fn ran_ids(&self) -> Vec<String> {
            self.ran.lock().unwrap().clone()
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
            Box::pin(async { Ok(Value::Null) })
        }

        fn run_menubar_item(&self, id: &str) {
            self.ran.lock().unwrap().push(id.to_owned());
        }
    }

    fn item(id: &str, label: &str, enabled: bool) -> BridgeMenubarItem {
        BridgeMenubarItem {
            menu: "File".to_owned(),
            id: id.to_owned(),
            label: label.to_owned(),
            after: Some("project.open".to_owned()),
            enabled,
        }
    }

    #[test]
    fn without_bridge_returns_empty_items_and_ignores_run() {
        let menubar = create_menubar_items(None);
        assert!(menubar.items().is_empty());
        menubar.run("ext.action");
        menubar.dispose();
    }

    #[test]
    fn updates_items_from_bridge_runs_items_and_cleans_up_via_root() {
        let bridge = FakeBridge::new();

        let (menubar, dispose) = create_root(|dispose| {
            let menubar = create_menubar_items(Some(Arc::clone(&bridge) as Arc<dyn Bridge>));
            (menubar, dispose)
        });

        assert_eq!(bridge.listener_count(), 1);
        assert!(menubar.items().is_empty());

        // Non-menubar messages are ignored.
        bridge.emit(BridgeMessage::Available {
            ipc: "ext".to_owned(),
            available: true,
        });
        assert!(menubar.items().is_empty());

        // Receiving menubarItems replaces the stored list.
        let first = vec![item("ext.one", "One", true), item("ext.two", "Two", false)];
        bridge.emit(BridgeMessage::MenubarItems {
            items: first.clone(),
        });
        assert_eq!(menubar.items(), first);

        let updated = vec![item("ext.one", "One Updated", false)];
        bridge.emit(BridgeMessage::MenubarItems {
            items: updated.clone(),
        });
        assert_eq!(menubar.items(), updated);

        menubar.run("ext.one");
        assert_eq!(bridge.ran_ids(), vec!["ext.one".to_owned()]);

        // Provider & hook contract.
        assert!(use_menubar_items(None).is_none());
        let provider = MenubarItemsProvider::new(Some(menubar.clone()));
        let from_ctx = use_menubar_items(Some(&provider)).expect("provided menubar items");
        assert_eq!(from_ctx.items(), updated);

        // Cleanup unsubscribes listener.
        dispose.dispose();
        assert_eq!(bridge.listener_count(), 0);
        bridge.emit(BridgeMessage::MenubarItems { items: Vec::new() });
        assert_eq!(menubar.items(), updated);
    }
}
