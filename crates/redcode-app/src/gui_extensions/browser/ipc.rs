//! 1:1 port of `packages/gui-extensions/src/browser/ipc.ts`.

pub use super::connection::{
    BrowserPaneClient as BrowserPane, BrowserPaneClient, ElementRect, InspectElement, InspectEvent,
    PageEvent, PaneEvent, RegisterInput, SiteInfo, Zoom,
};
use crate::gui_extensions::sdk::{CodecFn, Ipc, IpcMethodSpec, IpcSpec};
use crate::plugin_browser::rpc::{Action, Ref as BrowserRef, State as BrowserState, TabID};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The IPC channel identifier for the native browser pane (`BrowserPane.id`).
pub const BROWSER_PANE_ID: &str = "browser.pane";

/// The longest page icon data URL main reports: a 32px PNG is a few kilobytes; larger icons are dropped.
pub const MAX_ICON_URL: usize = 24_576;

/// Element metadata carried on comments (ref is optional once the page has navigated).
///
/// For the full IPC `PaneElement` schema including `rect`, see [`InspectElement`] and [`decode_pane_element`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneElement {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<BrowserRef>,
    pub selector: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

fn as_object<'a>(value: &'a Value, label: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{label} must be an object"))
}

fn require_string<'a>(obj: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
    obj.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{key} must be a string"))
}

fn optional_string<'a>(obj: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, String> {
    match obj.get(key) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a string")),
    }
}

fn require_bool(obj: &Map<String, Value>, key: &str) -> Result<bool, String> {
    obj.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| format!("{key} must be a boolean"))
}

fn require_finite(obj: &Map<String, Value>, key: &str) -> Result<f64, String> {
    let n = obj
        .get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("{key} must be a finite number"))?;
    if !n.is_finite() {
        return Err(format!("{key} must be a finite number"));
    }
    Ok(n)
}

fn check_text(value: &str, max: usize, field: &str) -> Result<(), String> {
    let len = value.chars().count();
    if !(1..=max).contains(&len) {
        return Err(format!("{field} length must be between 1 and {max}"));
    }
    Ok(())
}

fn check_detail(value: &str, max: usize, field: &str) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("{field} length must be at most {max}"));
    }
    Ok(())
}

fn check_binding(obj: &Map<String, Value>) -> Result<(), String> {
    let b = require_string(obj, "binding")?;
    check_text(b, 128, "binding")
}

fn check_tab_id(obj: &Map<String, Value>) -> Result<TabID, String> {
    let raw = require_string(obj, "tabID")?;
    TabID::parse(raw).map_err(|e| e.to_string())
}

/// Validates and decodes an IPC `PaneElement` (including border-box `rect` in native view DIPs).
pub fn decode_pane_element(value: Value) -> Result<InspectElement, String> {
    let obj = as_object(&value, "PaneElement")?;
    let r#ref = BrowserRef::parse(require_string(obj, "ref")?).map_err(|e| e.to_string())?;
    let selector = require_string(obj, "selector")?;
    check_detail(selector, 2_048, "selector")?;
    let label = require_string(obj, "label")?;
    check_detail(label, 512, "label")?;

    let role = optional_string(obj, "role")?;
    if let Some(r) = role {
        check_detail(r, 128, "role")?;
    }
    let name = optional_string(obj, "name")?;
    if let Some(n) = name {
        check_detail(n, 512, "name")?;
    }
    let text = optional_string(obj, "text")?;
    if let Some(t) = text {
        check_detail(t, 512, "text")?;
    }

    let rect_obj = obj
        .get("rect")
        .ok_or_else(|| "rect is required".to_owned())
        .and_then(|v| as_object(v, "rect"))?;
    let rect = ElementRect {
        x: require_finite(rect_obj, "x")?,
        y: require_finite(rect_obj, "y")?,
        width: require_finite(rect_obj, "width")?,
        height: require_finite(rect_obj, "height")?,
    };

    Ok(InspectElement {
        r#ref,
        selector: selector.to_owned(),
        label: label.to_owned(),
        role: role.map(str::to_owned),
        name: name.map(str::to_owned),
        text: text.map(str::to_owned),
        rect,
    })
}

/// Validates and decodes an IPC [`PaneEvent`] matching `PaneEvent` schema constraints in `ipc.ts`.
pub fn decode_pane_event(value: Value) -> Result<PaneEvent, String> {
    let obj = as_object(&value, "PaneEvent")?;
    let kind = require_string(obj, "type")?;

    match kind {
        "profile" => Ok(PaneEvent::Profile {
            persistent: require_bool(obj, "persistent")?,
        }),
        "focus" => Ok(PaneEvent::Focus {
            tab_id: check_tab_id(obj)?,
        }),
        "preview" => {
            let path = require_string(obj, "path")?;
            check_text(path, 2_048, "path")?;
            Ok(PaneEvent::Preview {
                path: path.to_owned(),
            })
        }
        "state" => {
            let raw_state = obj
                .get("state")
                .ok_or_else(|| "state is required".to_owned())?;
            let state = if raw_state.is_null() {
                None
            } else {
                Some(
                    serde_json::from_value::<BrowserState>(raw_state.clone())
                        .map_err(|e| format!("invalid Browser.State: {e}"))?,
                )
            };
            let error = optional_string(obj, "error")?.map(str::to_owned);
            Ok(PaneEvent::State { state, error })
        }
        "embed" => {
            let tab_id = check_tab_id(obj)?;
            let embed = require_string(obj, "embed")?;
            check_text(embed, 256, "embed")?;
            Ok(PaneEvent::Embed {
                tab_id,
                embed: embed.to_owned(),
            })
        }
        "inspect" => {
            let tab_id = check_tab_id(obj)?;
            let active = require_bool(obj, "active")?;
            let element = match obj.get("element") {
                None => None,
                Some(v) => Some(decode_pane_element(v.clone())?),
            };
            Ok(PaneEvent::Inspect(InspectEvent {
                tab_id,
                active,
                element,
            }))
        }
        "page" => {
            let tab_id = check_tab_id(obj)?;
            let icon = match optional_string(obj, "icon")? {
                None => None,
                Some(icon_str) => {
                    check_detail(icon_str, MAX_ICON_URL, "icon")?;
                    if !icon_str.starts_with("data:image/") {
                        return Err("icon must start with data:image/".to_owned());
                    }
                    Some(icon_str.to_owned())
                }
            };
            let zoom = require_finite(obj, "zoom")?;
            if !(0.25..=5.0).contains(&zoom) {
                return Err("zoom must be between 0.25 and 5".to_owned());
            }
            Ok(PaneEvent::Page(PageEvent { tab_id, icon, zoom }))
        }
        "address" => Ok(PaneEvent::Address {
            tab_id: check_tab_id(obj)?,
        }),
        other => Err(format!("unknown PaneEvent type: {other}")),
    }
}

fn codec<F>(validate: F) -> CodecFn
where
    F: Fn(&Value) -> Result<(), String> + Send + Sync + 'static,
{
    Arc::new(move |value: Value| {
        validate(&value)?;
        Ok(value)
    })
}

fn input_method<F>(validate: F) -> IpcMethodSpec
where
    F: Fn(&Value) -> Result<(), String> + Send + Sync + 'static,
{
    IpcMethodSpec {
        has_input: true,
        input: Some(codec(validate)),
        output: None,
    }
}

/// The native browser pane IPC definition (`Ipc.define({ id: "browser.pane", ... })`).
///
/// A binding is one registration of a session's pane by a window; its events go to that window only.
pub fn browser_pane() -> Ipc {
    let mut methods = BTreeMap::new();

    methods.insert(
        "register".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "register")?;
            check_binding(obj)?;
            let server = require_string(obj, "server")?;
            check_text(server, 16_384, "server")?;
            let session = require_string(obj, "session")?;
            check_text(session, 256, "session")?;
            if !session.starts_with("ses") {
                return Err("session must start with ses".to_owned());
            }
            if let Some(restore) = obj.get("restore") {
                serde_json::from_value::<BrowserState>(restore.clone())
                    .map_err(|e| format!("invalid restore state: {e}"))?;
            }
            Ok(())
        }),
    );

    methods.insert(
        "load".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "load")?;
            check_binding(obj)?;
            check_tab_id(obj)?;
            Ok(())
        }),
    );

    methods.insert(
        "command".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "command")?;
            check_binding(obj)?;
            let cmd = obj
                .get("command")
                .ok_or_else(|| "command is required".to_owned())?;
            serde_json::from_value::<Action>(cmd.clone())
                .map_err(|e| format!("invalid Browser.Action: {e}"))?;
            Ok(())
        }),
    );

    methods.insert(
        "inspect".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "inspect")?;
            check_binding(obj)?;
            check_tab_id(obj)?;
            require_bool(obj, "enabled")?;
            Ok(())
        }),
    );

    methods.insert(
        "highlight".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "highlight")?;
            check_binding(obj)?;
            check_tab_id(obj)?;
            if let Some(r) = optional_string(obj, "ref")? {
                BrowserRef::parse(r).map_err(|e| e.to_string())?;
            }
            Ok(())
        }),
    );

    methods.insert(
        "zoom".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "zoom")?;
            check_binding(obj)?;
            check_tab_id(obj)?;
            let z = require_string(obj, "zoom")?;
            if !matches!(z, "in" | "out" | "reset") {
                return Err("zoom must be one of in, out, reset".to_owned());
            }
            Ok(())
        }),
    );

    methods.insert(
        "site".to_owned(),
        IpcMethodSpec {
            has_input: true,
            input: Some(codec(|value| {
                let obj = as_object(value, "site")?;
                check_binding(obj)?;
                check_tab_id(obj)?;
                Ok(())
            })),
            output: Some(codec(|value| {
                let obj = as_object(value, "site.output")?;
                obj.get("cookies")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| "cookies must be a non-negative integer".to_owned())?;
                Ok(())
            })),
        },
    );

    methods.insert(
        "clearSite".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "clearSite")?;
            check_binding(obj)?;
            check_tab_id(obj)?;
            Ok(())
        }),
    );

    methods.insert(
        "profile".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "profile")?;
            check_binding(obj)?;
            require_bool(obj, "persistent")?;
            Ok(())
        }),
    );

    methods.insert(
        "close".to_owned(),
        input_method(|value| {
            let obj = as_object(value, "close")?;
            check_binding(obj)?;
            Ok(())
        }),
    );

    let mut events = BTreeMap::new();
    events.insert(
        "event".to_owned(),
        codec(|value| {
            let obj = as_object(value, "event")?;
            require_string(obj, "binding")?;
            let ev = obj
                .get("event")
                .ok_or_else(|| "event is required".to_owned())?;
            decode_pane_event(ev.clone())?;
            Ok(())
        }),
    );

    Ipc::define(IpcSpec {
        id: BROWSER_PANE_ID.to_owned(),
        state: None,
        methods,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::uuid::uuid;
    use serde_json::json;

    fn tab_id() -> String {
        format!("tab_{}", uuid())
    }

    #[test]
    fn browser_pane_ipc_spec_defines_all_methods_and_validates_inputs() {
        let ipc = browser_pane();
        assert_eq!(ipc.id, "browser.pane");
        assert_eq!(ipc.spec.methods.len(), 10);
        assert!(ipc.spec.events.contains_key("event"));

        let register = ipc.spec.methods["register"].input.as_ref().unwrap();
        assert!(
            register(json!({
                "binding": "bind-1",
                "server": "http://127.0.0.1:4096",
                "session": "ses_abc"
            }))
            .is_ok()
        );
        // Session must start with "ses".
        assert!(
            register(json!({
                "binding": "bind-1",
                "server": "http://127.0.0.1:4096",
                "session": "bad_abc"
            }))
            .is_err()
        );
        // Binding cannot be empty.
        assert!(
            register(json!({
                "binding": "",
                "server": "http://127.0.0.1:4096",
                "session": "ses_abc"
            }))
            .is_err()
        );

        let tid = tab_id();
        let zoom = ipc.spec.methods["zoom"].input.as_ref().unwrap();
        assert!(zoom(json!({ "binding": "b", "tabID": tid, "zoom": "in" })).is_ok());
        assert!(zoom(json!({ "binding": "b", "tabID": tid, "zoom": "huge" })).is_err());

        let site_out = ipc.spec.methods["site"].output.as_ref().unwrap();
        assert!(site_out(json!({ "cookies": 0 })).is_ok());
        assert!(site_out(json!({ "cookies": -1 })).is_err());
    }

    #[test]
    fn pane_event_codec_validates_icon_zoom_and_inspect_element() {
        let tid = tab_id();
        let ev = decode_pane_event(json!({
            "type": "page",
            "tabID": tid,
            "icon": "data:image/png;base64,AAAA",
            "zoom": 1.25
        }))
        .unwrap();
        assert!(matches!(ev, PaneEvent::Page(_)));

        // Rejects non-image icon URLs.
        assert!(
            decode_pane_event(json!({
                "type": "page",
                "tabID": tid,
                "icon": "https://example.com/favicon.ico",
                "zoom": 1.0
            }))
            .is_err()
        );

        // Rejects icon URLs exceeding MAX_ICON_URL.
        let huge_icon = format!("data:image/png;base64,{}", "A".repeat(MAX_ICON_URL));
        assert!(
            decode_pane_event(json!({
                "type": "page",
                "tabID": tid,
                "icon": huge_icon,
                "zoom": 1.0
            }))
            .is_err()
        );

        // Rejects zoom outside [0.25, 5].
        assert!(
            decode_pane_event(json!({ "type": "page", "tabID": tid, "zoom": 0.1 })).is_err()
        );
        assert!(
            decode_pane_event(json!({ "type": "page", "tabID": tid, "zoom": 5.5 })).is_err()
        );

        // Inspect event validates PaneElement including rect.
        let inspect = decode_pane_event(json!({
            "type": "inspect",
            "tabID": tid,
            "active": true,
            "element": {
                "ref": "e1",
                "selector": "button#go",
                "label": "button#go",
                "role": "button",
                "rect": { "x": 10.0, "y": 20.0, "width": 80.0, "height": 32.0 }
            }
        }))
        .unwrap();
        assert!(matches!(inspect, PaneEvent::Inspect(_)));

        // Missing rect fails.
        assert!(
            decode_pane_event(json!({
                "type": "inspect",
                "tabID": tid,
                "active": true,
                "element": {
                    "ref": "e1",
                    "selector": "button#go",
                    "label": "button#go"
                }
            }))
            .is_err()
        );
    }
}
