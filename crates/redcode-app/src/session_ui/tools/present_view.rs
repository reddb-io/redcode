//! 1:1 headless port of `packages/session-ui/src/tools/present-view.tsx`.
//!
//! Sandboxed inline widget view-model and read-only MCP App message bridge lifecycle (Rule 6 — no DOM/JSX).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::session_ui::tools::mcp_app_bridge::{ReadOnlyBridge, read_only_bridge, sandbox_document};

pub const PRESENT_VIEW_COMPONENT: &str = "present-view-frame";
pub const PRESENT_VIEW_SANDBOX: &str = "allow-scripts";
pub const PRESENT_VIEW_REFERRER_POLICY: &str = "no-referrer";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InlineWidget {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub html: String,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PresentViewFrameProps {
    pub widget: InlineWidget,
    pub input: Map<String, Value>,
    pub output: String,
}

type BridgeSend = Box<dyn FnMut(Value) + Send>;
type BridgeResize = Box<dyn FnMut(u32) + Send>;

/// Headless view-model & bridge controller mirroring `PresentViewFrame` in
/// `packages/session-ui/src/tools/present-view.tsx`.
pub struct PresentViewFrame {
    title: String,
    summary: Option<String>,
    srcdoc: String,
    height: Arc<AtomicU32>,
    outbound: Arc<Mutex<Vec<Value>>>,
    bridge: ReadOnlyBridge<BridgeSend, BridgeResize>,
    mounted: bool,
}

impl PresentViewFrame {
    pub fn new(props: PresentViewFrameProps) -> Self {
        let srcdoc = sandbox_document(&props.widget.html);
        let height = Arc::new(AtomicU32::new(props.widget.height));
        let outbound: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));

        let outbound_cb = Arc::clone(&outbound);
        let send: BridgeSend = Box::new(move |message: Value| {
            // Mirrors `JSON.parse(JSON.stringify(message))` structured clone before postMessage.
            let cloned = serde_json::to_string(&message)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .unwrap_or(message);
            if let Ok(mut queue) = outbound_cb.lock() {
                queue.push(cloned);
            }
        });

        let height_cb = Arc::clone(&height);
        let on_resize: BridgeResize = Box::new(move |next_height: u32| {
            height_cb.store(next_height, Ordering::Relaxed);
        });

        let bridge = read_only_bridge(
            props.input,
            props.output,
            props.widget.data,
            send,
            Some(on_resize),
        );

        Self {
            title: props.widget.title,
            summary: props.widget.summary,
            srcdoc,
            height,
            outbound,
            bridge,
            mounted: false,
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }

    pub fn srcdoc(&self) -> &str {
        &self.srcdoc
    }

    pub fn height(&self) -> u32 {
        self.height.load(Ordering::Relaxed)
    }

    pub fn sandbox(&self) -> &'static str {
        PRESENT_VIEW_SANDBOX
    }

    pub fn referrer_policy(&self) -> &'static str {
        PRESENT_VIEW_REFERRER_POLICY
    }

    pub fn is_mounted(&self) -> bool {
        self.mounted
    }

    /// Mirrors `onMount`: attaches the window message listener for the sandboxed iframe.
    pub fn mount(&mut self) {
        self.mounted = true;
    }

    /// Mirrors `onCleanup`: removes the window message listener.
    pub fn unmount(&mut self) {
        self.mounted = false;
    }

    /// Handles a `window` `message` event. Only forwards messages when mounted, coming from this
    /// frame's `contentWindow`, and originating from the opaque sandbox (`origin === "null"`).
    /// Returns any outbound bridge messages emitted for `frame.contentWindow.postMessage(...)`.
    pub fn handle_message(&mut self, from_frame: bool, origin: &str, data: &Value) -> Vec<Value> {
        if !self.mounted || !from_frame || origin != "null" {
            return Vec::new();
        }
        self.bridge.receive(data);
        self.drain_outbound()
    }

    pub fn drain_outbound(&self) -> Vec<Value> {
        self.outbound
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_props() -> PresentViewFrameProps {
        let mut input = Map::new();
        input.insert("query".to_owned(), json!("status:open"));
        PresentViewFrameProps {
            widget: InlineWidget {
                title: "Issue summary".to_owned(),
                summary: Some("3 open issues".to_owned()),
                html: "<main>Hello</main>".to_owned(),
                height: 240,
                data: Some(json!({ "open": 3 })),
            },
            input,
            output: "Three open issues".to_owned(),
        }
    }

    #[test]
    fn builds_sandboxed_srcdoc_and_ignores_untrusted_or_unmounted_messages() {
        let mut frame = PresentViewFrame::new(sample_props());
        assert_eq!(frame.title(), "Issue summary");
        assert_eq!(frame.summary(), Some("3 open issues"));
        assert_eq!(frame.height(), 240);
        assert_eq!(frame.sandbox(), "allow-scripts");
        assert_eq!(frame.referrer_policy(), "no-referrer");
        assert!(frame.srcdoc().contains("Content-Security-Policy"));
        assert!(frame.srcdoc().ends_with("<main>Hello</main>"));

        let init = json!({ "jsonrpc": "2.0", "method": "ui/initialize", "id": 1 });

        // Unmounted -> ignored
        assert!(frame.handle_message(true, "null", &init).is_empty());

        frame.mount();
        assert!(frame.is_mounted());

        // Wrong source or non-opaque origin -> ignored
        assert!(frame.handle_message(false, "null", &init).is_empty());
        assert!(
            frame
                .handle_message(true, "https://example.com", &init)
                .is_empty()
        );

        // Trusted opaque sandbox frame message -> completes handshake and delivers tool payload
        let reply = frame.handle_message(true, "null", &init);
        assert_eq!(reply.len(), 1);
        assert_eq!(reply[0]["id"], 1);
        assert_eq!(reply[0]["result"]["hostInfo"]["name"], "Redcode");

        let ready = json!({ "jsonrpc": "2.0", "method": "ui/notifications/initialized" });
        let payloads = frame.handle_message(true, "null", &ready);
        assert_eq!(payloads.len(), 2);
        assert_eq!(payloads[0]["method"], "ui/notifications/tool-input");
        assert_eq!(payloads[0]["params"]["arguments"]["query"], "status:open");
        assert_eq!(payloads[1]["method"], "ui/notifications/tool-result");
        assert_eq!(payloads[1]["params"]["structuredContent"]["open"], 3);
    }

    #[test]
    fn updates_clamped_height_on_size_changed_and_stops_after_unmount() {
        let mut frame = PresentViewFrame::new(sample_props());
        frame.mount();

        let resize = json!({
            "jsonrpc": "2.0",
            "method": "ui/notifications/size-changed",
            "params": { "height": 420 }
        });
        assert!(frame.handle_message(true, "null", &resize).is_empty());
        assert_eq!(frame.height(), 420);

        // Clamps above max 900
        let huge = json!({
            "jsonrpc": "2.0",
            "method": "ui/notifications/size-changed",
            "params": { "height": 2000 }
        });
        frame.handle_message(true, "null", &huge);
        assert_eq!(frame.height(), 900);

        frame.unmount();
        assert!(!frame.is_mounted());
        let after_unmount = json!({
            "jsonrpc": "2.0",
            "method": "ui/notifications/size-changed",
            "params": { "height": 300 }
        });
        frame.handle_message(true, "null", &after_unmount);
        assert_eq!(frame.height(), 900);
    }
}
