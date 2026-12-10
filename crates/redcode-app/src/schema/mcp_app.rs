//! 1:1 port of `packages/schema/src/mcp-app.ts`.

use crate::schema::rpc::{self, Definition, ErrorMap, Method};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const MIME: &str = "text/html;profile=mcp-app";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    pub server: String,
    pub tool: String,
    pub uri: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub uri: Option<String>,
    pub model: bool,
}

pub fn descriptor(meta: Option<&Map<String, Value>>) -> Descriptor {
    let ui = meta.and_then(|m| m.get("ui")).and_then(Value::as_object);
    let uri_val = match ui.and_then(|u| u.get("resourceUri")) {
        Some(v) => Some(v),
        None => meta.and_then(|m| m.get("ui/resourceUri")),
    };
    let visibility = ui.and_then(|u| u.get("visibility"));
    let uri = uri_val
        .and_then(Value::as_str)
        .filter(|s| s.starts_with("ui://"))
        .map(str::to_owned);
    let model = match visibility {
        None => true,
        Some(Value::Array(items)) => items.iter().any(|v| v.as_str() == Some("model")),
        Some(_) => false,
    };
    Descriptor { uri, model }
}

pub fn definition() -> Definition {
    let mut errors = ErrorMap::new();
    errors.insert("unavailable".into(), json!({ "type": "object" }));
    let mut methods = BTreeMap::new();
    methods.insert(
        "document".into(),
        Method {
            input: json!({
                "type": "object",
                "properties": {
                    "server": { "type": "string" },
                    "tool": { "type": "string" },
                    "uri": { "type": "string" },
                    "sessionID": { "type": "string" }
                },
                "required": ["server", "tool", "uri", "sessionID"]
            }),
            output: json!({ "type": "string" }),
            errors: Some(errors),
        },
    );
    rpc::define(Definition {
        id: "redcode.mcp-app".into(),
        methods,
        events: BTreeMap::new(),
    })
    .expect("valid static redcode.mcp-app RPC definition")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn only_mcp_ui_resources_are_views_and_app_only_tools_stay_hidden_from_the_model() {
        assert_eq!(
            descriptor(Some(&obj(json!({ "ui/resourceUri": "ui://old/view" })))),
            Descriptor {
                uri: Some("ui://old/view".into()),
                model: true,
            }
        );
        assert_eq!(
            descriptor(Some(&obj(json!({
                "ui": { "resourceUri": "https://example.com", "visibility": ["app"] }
            })))),
            Descriptor {
                uri: None,
                model: false,
            }
        );
        assert!(
            descriptor(Some(&obj(json!({
                "ui": { "resourceUri": "ui://test", "visibility": ["model"] }
            }))))
            .model
        );
    }
}
