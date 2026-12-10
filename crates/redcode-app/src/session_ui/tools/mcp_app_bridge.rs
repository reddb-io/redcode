//! 1:1 port of `packages/session-ui/src/tools/mcp-app-bridge.ts`.
//!
//! A read-only MCP Apps host. The opaque sandbox receives only this tool's displayed input and result.

use serde_json::{Map, Value, json};

pub const PROTOCOL: &str = "2026-01-26";

pub fn sandbox_document(html: &str) -> String {
    format!(
        "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; form-action 'none'; base-uri 'none'; connect-src 'none'; frame-src 'none'\">{html}"
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BridgeState {
    New,
    Initializing,
    Ready,
}

pub struct ReadOnlyBridge<S, R> {
    input: Map<String, Value>,
    output: String,
    structured: Option<Value>,
    send: S,
    on_resize: Option<R>,
    state: BridgeState,
}

impl<S, R> ReadOnlyBridge<S, R>
where
    S: FnMut(Value),
    R: FnMut(u32),
{
    pub fn receive(&mut self, value: &Value) {
        let Some(obj) = value.as_object() else {
            return;
        };
        if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return;
        }
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            return;
        };

        let Some(id) = obj.get("id") else {
            if method == "ui/notifications/size-changed" {
                if let Some(ref mut on_resize) = self.on_resize
                    && let Some(height) = obj
                        .get("params")
                        .and_then(Value::as_object)
                        .and_then(|p| p.get("height"))
                        .and_then(Value::as_f64)
                    && height.is_finite()
                {
                    let clamped = height.round().clamp(120.0, 900.0) as u32;
                    on_resize(clamped);
                }
                return;
            }
            if method != "ui/notifications/initialized" || self.state != BridgeState::Initializing {
                return;
            }
            self.state = BridgeState::Ready;
            (self.send)(json!({
                "jsonrpc": "2.0",
                "method": "ui/notifications/tool-input",
                "params": { "arguments": Value::Object(self.input.clone()) }
            }));
            let mut result = Map::new();
            result.insert(
                "content".to_owned(),
                if self.output.is_empty() {
                    json!([])
                } else {
                    json!([{ "type": "text", "text": self.output }])
                },
            );
            if let Some(ref structured) = self.structured {
                result.insert("structuredContent".to_owned(), structured.clone());
            }
            (self.send)(json!({
                "jsonrpc": "2.0",
                "method": "ui/notifications/tool-result",
                "params": Value::Object(result)
            }));
            return;
        };

        if !(id.is_string() || id.is_number()) {
            return;
        }
        if method == "ui/initialize" && self.state == BridgeState::New {
            self.state = BridgeState::Initializing;
            (self.send)(json!({
                "jsonrpc": "2.0",
                "id": id.clone(),
                "result": {
                    "protocolVersion": PROTOCOL,
                    "hostInfo": { "name": "Redcode", "version": "1" },
                    "hostCapabilities": { "sandbox": { "csp": {}, "permissions": {} } },
                    "hostContext": { "displayMode": "inline" }
                }
            }));
            return;
        }
        (self.send)(json!({
            "jsonrpc": "2.0",
            "id": id.clone(),
            "error": {
                "code": -32601,
                "message": "This read-only view does not support that method."
            }
        }));
    }
}

pub fn read_only_bridge<S, R>(
    input: Map<String, Value>,
    output: impl Into<String>,
    structured: Option<Value>,
    send: S,
    on_resize: Option<R>,
) -> ReadOnlyBridge<S, R>
where
    S: FnMut(Value),
    R: FnMut(u32),
{
    ReadOnlyBridge {
        input,
        output: output.into(),
        structured,
        send,
        on_resize,
        state: BridgeState::New,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_gets_retained_tool_response_once_after_handshake_and_cannot_call_host_tools() {
        use std::cell::RefCell;

        let messages: RefCell<Vec<Value>> = RefCell::new(Vec::new());
        let mut input = Map::new();
        input.insert("filter".to_owned(), json!("open"));

        let mut bridge = read_only_bridge::<_, fn(u32)>(
            input,
            "Three matches",
            Some(json!({ "count": 3 })),
            |m| messages.borrow_mut().push(m),
            None,
        );
        let ready = json!({ "jsonrpc": "2.0", "method": "ui/notifications/initialized" });
        bridge.receive(&ready);
        assert!(messages.borrow().is_empty());

        bridge.receive(&json!({ "jsonrpc": "2.0", "method": "ui/initialize", "id": 1 }));
        bridge.receive(&ready);
        bridge.receive(&ready);
        bridge.receive(&json!({ "jsonrpc": "2.0", "method": "tools/call", "id": 2 }));

        let messages = messages.borrow();
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[0]["id"], 1);
        assert!(messages[0]["result"]["hostCapabilities"]["sandbox"].is_object());
        assert_eq!(messages[1]["method"], "ui/notifications/tool-input");
        assert_eq!(messages[1]["params"]["arguments"]["filter"], "open");
        assert_eq!(messages[2]["method"], "ui/notifications/tool-result");
        assert_eq!(messages[2]["params"]["structuredContent"]["count"], 3);
        assert_eq!(messages[3]["id"], 2);
        assert_eq!(messages[3]["error"]["code"], -32601);
    }

    #[test]
    fn host_network_policy_precedes_resource_markup() {
        let doc = sandbox_document("<p>hello</p>");
        let csp_idx = doc.find("Content-Security-Policy").unwrap();
        let body_idx = doc.find("<p>").unwrap();
        assert!(csp_idx < body_idx);
        assert!(doc.contains("connect-src 'none'"));
    }

    #[test]
    fn clamps_size_changed_heights_within_safe_inline_bounds() {
        let mut heights: Vec<u32> = Vec::new();
        let mut bridge = read_only_bridge(
            Map::new(),
            "",
            None,
            |_| {},
            Some(|h| heights.push(h)),
        );
        bridge.receive(&json!({
            "jsonrpc": "2.0",
            "method": "ui/notifications/size-changed",
            "params": { "height": 40 }
        }));
        bridge.receive(&json!({
            "jsonrpc": "2.0",
            "method": "ui/notifications/size-changed",
            "params": { "height": 480 }
        }));
        bridge.receive(&json!({
            "jsonrpc": "2.0",
            "method": "ui/notifications/size-changed",
            "params": { "height": 5000 }
        }));
        assert_eq!(heights, vec![120, 480, 900]);
    }
}
