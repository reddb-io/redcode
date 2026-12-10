//! 1:1 port of `packages/app/src/runtime/server/errors.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigIssue {
    pub message: String,
    pub path: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigInvalidData {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issues: Option<Vec<ConfigIssue>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigInvalidError {
    pub name: String,
    pub data: ConfigInvalidData,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelNotFoundData {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestions: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderModelNotFoundError {
    pub name: String,
    pub data: ProviderModelNotFoundData,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerErrorValue {
    Error {
        message: String,
        cause: Option<Value>,
    },
    Json(Value),
    Text(String),
}

pub type Translator<'a> = &'a dyn Fn(&str, Option<&BTreeMap<&str, String>>) -> String;

fn tr(
    translator: Option<Translator<'_>>,
    key: &str,
    text: String,
    vars: Option<&BTreeMap<&str, String>>,
) -> String {
    let Some(t) = translator else {
        return text;
    };
    let out = t(key, vars);
    if out.is_empty() || out == key {
        text
    } else {
        out
    }
}

fn unwrap_named_error(error: &ServerErrorValue) -> Option<&Value> {
    match error {
        ServerErrorValue::Error { cause, .. } => {
            let cause_val = cause.as_ref()?;
            if let Some(body) = cause_val.as_object().and_then(|o| o.get("body")) {
                Some(body)
            } else {
                Some(cause_val)
            }
        }
        ServerErrorValue::Json(v) => Some(v),
        ServerErrorValue::Text(_) => None,
    }
}

fn as_config_invalid(value: &Value) -> Option<ConfigInvalidError> {
    let obj = value.as_object()?;
    if obj.get("name").and_then(Value::as_str) != Some("ConfigInvalidError") {
        return None;
    }
    if !obj.get("data").is_some_and(Value::is_object) {
        return None;
    }
    serde_json::from_value::<ConfigInvalidError>(value.clone()).ok()
}

fn as_provider_model_not_found(value: &Value) -> Option<ProviderModelNotFoundError> {
    let obj = value.as_object()?;
    if obj.get("name").and_then(Value::as_str) != Some("ProviderModelNotFoundError") {
        return None;
    }
    if !obj.get("data").is_some_and(Value::is_object) {
        return None;
    }
    serde_json::from_value::<ProviderModelNotFoundError>(value.clone()).ok()
}

pub fn format_server_error(
    error: &ServerErrorValue,
    translate: Option<Translator<'_>>,
    fallback: Option<&str>,
) -> String {
    if let Some(unwrapped) = unwrap_named_error(error) {
        if let Some(cfg_err) = as_config_invalid(unwrapped) {
            return parse_readable_config_invalid_error(&cfg_err, translate);
        }
        if let Some(model_err) = as_provider_model_not_found(unwrapped) {
            return parse_readable_provider_model_not_found_error(&model_err, translate);
        }
        if let Some(msg) = unwrapped
            .as_object()
            .and_then(|o| o.get("message"))
            .and_then(Value::as_str)
            && !msg.is_empty()
        {
            return msg.to_string();
        }
    }

    match error {
        ServerErrorValue::Error { message, .. } if !message.is_empty() => return message.clone(),
        ServerErrorValue::Text(text) if !text.is_empty() => return text.clone(),
        ServerErrorValue::Json(Value::String(s)) if !s.is_empty() => return s.clone(),
        _ => {}
    }

    if let Some(fb) = fallback
        && !fb.is_empty()
    {
        return fb.to_string();
    }

    tr(
        translate,
        "error.chain.unknown",
        "Unknown error".to_string(),
        None,
    )
}

fn session_not_found_message(session_id: &str) -> String {
    format!("Session not found: {session_id}")
}

pub fn session_not_found_error(session_id: &str) -> ServerErrorValue {
    ServerErrorValue::Error {
        message: session_not_found_message(session_id),
        cause: None,
    }
}

pub fn is_local_session_not_found_error(error: &ServerErrorValue, session_id: &str) -> bool {
    matches!(error, ServerErrorValue::Error { message, .. } if *message == session_not_found_message(session_id))
}

pub fn is_session_not_found_error(error: &ServerErrorValue, session_id: &str) -> bool {
    let Some(obj) = unwrap_named_error(error).and_then(Value::as_object) else {
        return false;
    };
    obj.get("_tag").and_then(Value::as_str) == Some("SessionNotFoundError")
        && obj.get("sessionID").and_then(Value::as_str) == Some(session_id)
}

pub fn parse_readable_config_invalid_error(
    error_input: &ConfigInvalidError,
    translator: Option<Translator<'_>>,
) -> String {
    let file = match error_input.data.path.as_deref() {
        Some(p) if !p.is_empty() && p != "config" => p,
        _ => "config",
    };
    let detail = error_input
        .data
        .message
        .as_deref()
        .map(str::trim)
        .unwrap_or("");

    let issues: Vec<String> = error_input
        .data
        .issues
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .filter_map(|issue| {
            let msg = issue.message.trim();
            if msg.is_empty() {
                return None;
            }
            if issue.path.is_empty() {
                Some(msg.to_string())
            } else {
                Some(format!("{}: {msg}", issue.path.join(".")))
            }
        })
        .collect();

    let msg = if issues.is_empty() {
        detail.to_string()
    } else {
        issues.join("\n")
    };

    if msg.is_empty() {
        let mut vars = BTreeMap::new();
        vars.insert("path", file.to_string());
        return tr(
            translator,
            "error.chain.configInvalid",
            format!("Config file at {file} is invalid"),
            Some(&vars),
        );
    }

    let mut vars = BTreeMap::new();
    vars.insert("path", file.to_string());
    vars.insert("message", msg.clone());
    tr(
        translator,
        "error.chain.configInvalidWithMessage",
        format!("Config file at {file} is invalid: {msg}"),
        Some(&vars),
    )
}

fn parse_readable_provider_model_not_found_error(
    error_input: &ProviderModelNotFoundError,
    translator: Option<Translator<'_>>,
) -> String {
    let p = error_input.data.provider_id.trim();
    let m = error_input.data.model_id.trim();
    let list: Vec<&str> = error_input
        .data
        .suggestions
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .collect();

    let mut body_vars = BTreeMap::new();
    body_vars.insert("provider", p.to_string());
    body_vars.insert("model", m.to_string());
    let body = tr(
        translator,
        "error.chain.modelNotFound",
        format!("Model not found: {p}/{m}"),
        Some(&body_vars),
    );
    let tail = tr(
        translator,
        "error.chain.checkConfig",
        "Check your config (opencode.json) provider/model names".to_string(),
        None,
    );

    if !list.is_empty() {
        let suggestions = list.iter().take(5).copied().collect::<Vec<_>>().join(", ");
        let mut sug_vars = BTreeMap::new();
        sug_vars.insert("suggestions", suggestions.clone());
        let did_you_mean = tr(
            translator,
            "error.chain.didYouMean",
            format!("Did you mean: {suggestions}"),
            Some(&sug_vars),
        );
        return [body, did_you_mean, tail].join("\n");
    }

    [body, tail].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn mock_translate(key: &str, vars: Option<&BTreeMap<&str, String>>) -> String {
        let template = match key {
            "error.chain.unknown" => "Erro desconhecido",
            "error.chain.configInvalid" => "Arquivo de config em {{path}} invalido",
            "error.chain.configInvalidWithMessage" => {
                "Arquivo de config em {{path}} invalido: {{message}}"
            }
            "error.chain.modelNotFound" => "Modelo nao encontrado: {{provider}}/{{model}}",
            "error.chain.didYouMean" => "Voce quis dizer: {{suggestions}}",
            "error.chain.checkConfig" => "Revise provider/model no config",
            _ => return key.to_string(),
        };
        let mut out = template.to_string();
        if let Some(vars) = vars {
            for (k, v) in vars {
                out = out.replace(&format!("{{{{{k}}}}}"), v);
            }
        }
        out
    }

    #[test]
    fn parse_readable_config_invalid_error_formats_issues_with_file_path() {
        let error = ConfigInvalidError {
            name: "ConfigInvalidError".to_string(),
            data: ConfigInvalidData {
                path: Some("opencode.config.ts".to_string()),
                message: None,
                issues: Some(vec![
                    ConfigIssue {
                        path: vec!["settings".to_string(), "host".to_string()],
                        message: "Required".to_string(),
                    },
                    ConfigIssue {
                        path: vec!["mode".to_string()],
                        message: "Invalid".to_string(),
                    },
                ]),
            },
        };
        assert_eq!(
            parse_readable_config_invalid_error(&error, Some(&mock_translate)),
            "Arquivo de config em opencode.config.ts invalido: settings.host: Required\nmode: Invalid"
        );
    }

    #[test]
    fn format_server_error_handles_all_cases() {
        let cases = [
            (
                ServerErrorValue::Json(json!({
                    "name": "ConfigInvalidError",
                    "data": { "path": "config", "message": "  Bad value  " }
                })),
                "Arquivo de config em config invalido: Bad value",
            ),
            (
                ServerErrorValue::Json(json!({
                    "name": "ConfigInvalidError",
                    "data": { "message": "Missing host" }
                })),
                "Arquivo de config em config invalido: Missing host",
            ),
            (
                ServerErrorValue::Error {
                    message: "Request failed with status 503".to_string(),
                    cause: None,
                },
                "Request failed with status 503",
            ),
            (
                ServerErrorValue::Json(json!({
                    "_tag": "FileNotFoundError",
                    "path": "deleted.txt",
                    "message": "File not found: deleted.txt"
                })),
                "File not found: deleted.txt",
            ),
            (
                ServerErrorValue::Text("Failed to connect to server".to_string()),
                "Failed to connect to server",
            ),
            (ServerErrorValue::Json(json!(0)), "Erro desconhecido"),
            (
                ServerErrorValue::Json(json!({
                    "name": "ServerTimeoutError",
                    "data": { "seconds": 30 }
                })),
                "Erro desconhecido",
            ),
            (
                ServerErrorValue::Json(json!({
                    "name": "ProviderModelNotFoundError",
                    "data": { "providerID": "openai", "modelID": "gpt-4.1" }
                })),
                "Modelo nao encontrado: openai/gpt-4.1\nRevise provider/model no config",
            ),
            (
                ServerErrorValue::Json(json!({
                    "name": "ProviderModelNotFoundError",
                    "data": { "providerID": "x", "modelID": "y", "suggestions": ["x/y2", "x/y3"] }
                })),
                "Modelo nao encontrado: x/y\nVoce quis dizer: x/y2, x/y3\nRevise provider/model no config",
            ),
            (
                ServerErrorValue::Error {
                    message: "ConfigInvalidError".to_string(),
                    cause: Some(json!({
                        "body": { "name": "ConfigInvalidError", "data": { "message": "Missing host" } },
                        "status": 400
                    })),
                },
                "Arquivo de config em config invalido: Missing host",
            ),
        ];

        for (error, expected) in cases {
            assert_eq!(
                format_server_error(&error, Some(&mock_translate), None),
                expected
            );
        }
    }

    #[test]
    fn is_session_not_found_error_matches_and_rejects_correctly() {
        let body = json!({
            "_tag": "SessionNotFoundError",
            "sessionID": "ses_missing",
            "message": "Session not found"
        });
        assert!(is_session_not_found_error(
            &ServerErrorValue::Error {
                message: "Session not found".to_string(),
                cause: Some(json!({ "body": body, "status": 404 })),
            },
            "ses_missing"
        ));
        assert!(is_session_not_found_error(
            &ServerErrorValue::Error {
                message: "Unknown error".to_string(),
                cause: Some(body.clone()),
            },
            "ses_missing"
        ));
        assert!(!is_session_not_found_error(
            &ServerErrorValue::Error {
                message: "Session not found".to_string(),
                cause: Some(json!({ "body": body, "status": 404 })),
            },
            "ses_tab"
        ));
        assert!(!is_session_not_found_error(
            &ServerErrorValue::Error {
                message: "Provider not found".to_string(),
                cause: Some(json!({
                    "body": { "_tag": "ProviderNotFoundError", "providerID": "missing" },
                    "status": 404
                })),
            },
            "ses_tab"
        ));

        let local = session_not_found_error("ses_1");
        assert!(is_local_session_not_found_error(&local, "ses_1"));
        assert!(!is_local_session_not_found_error(&local, "ses_2"));
    }
}
