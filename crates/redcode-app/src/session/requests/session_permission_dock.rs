//! 1:1 port of `packages/app/src/session/requests/session-permission-dock.tsx`.
//!
//! Pure headless permission dock input formatting and decision service state (Rule 6).

pub use crate::schema::permission::Reply as PermissionDecision;
use crate::schema::permission::Request as PermissionRequest;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::Arc;

pub type PermissionDecideFn = Arc<dyn Fn(PermissionDecision) + Send + Sync>;
pub type PermissionTranslateFn = Arc<dyn Fn(&str) -> String + Send + Sync>;

pub fn permission_input_lines(metadata: Option<&Map<String, Value>>) -> Vec<String> {
    let Some(Value::Object(input)) = metadata.and_then(|meta| meta.get("input")) else {
        return Vec::new();
    };

    input
        .iter()
        .map(|(key, value)| match value {
            Value::String(text) => format!("{key}: {text}"),
            other => format!(
                "{key}: {}",
                serde_json::to_string(other).unwrap_or_default()
            ),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPermissionSnapshot {
    pub action: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub input: Vec<String>,
    pub resources: Vec<String>,
    pub responding: bool,
}

#[derive(Clone)]
pub struct SessionPermissionProps {
    pub request: PermissionRequest,
    pub responding: bool,
    pub on_decide: PermissionDecideFn,
    pub translate: Option<PermissionTranslateFn>,
}

#[derive(Clone)]
pub struct SessionPermissionServices {
    props: SessionPermissionProps,
}

impl SessionPermissionServices {
    pub fn snapshot(&self) -> SessionPermissionSnapshot {
        let key = format!(
            "settings.permissions.tool.{}.description",
            self.props.request.action
        );
        let translated = match &self.props.translate {
            Some(t) => t(&key),
            None => key.clone(),
        };
        let description = if translated == key {
            String::new()
        } else {
            translated
        };

        SessionPermissionSnapshot {
            action: self.props.request.action.clone(),
            description,
            message: self.props.request.message.clone(),
            input: permission_input_lines(self.props.request.metadata.as_ref()),
            resources: self.props.request.resources.clone(),
            responding: self.props.responding,
        }
    }

    pub fn decide(&self, response: PermissionDecision) {
        (self.props.on_decide)(response);
    }
}

pub fn create_session_permission_services(
    props: SessionPermissionProps,
) -> SessionPermissionServices {
    SessionPermissionServices { props }
}

/// Headless permission dock controller container mirroring `SessionPermissionDock`.
#[derive(Clone)]
pub struct SessionPermissionDock {
    services: SessionPermissionServices,
}

impl SessionPermissionDock {
    pub fn new(props: SessionPermissionProps) -> Self {
        Self {
            services: create_session_permission_services(props),
        }
    }

    pub fn services(&self) -> &SessionPermissionServices {
        &self.services
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::permission;
    use crate::schema::session_id::SessionID;
    use serde_json::json;
    use std::sync::Mutex;

    fn meta_from_value(value: Value) -> Map<String, Value> {
        match value {
            Value::Object(map) => map,
            _ => panic!("expected JSON object"),
        }
    }

    #[test]
    fn formats_strings_and_structured_mcp_arguments_without_truncating_them() {
        let body = "x".repeat(3_000);
        let metadata = meta_from_value(json!({
            "input": {
                "issueId": "ENG-1",
                "labels": ["bug"],
                "enabled": true,
                "body": body,
            }
        }));

        assert_eq!(
            permission_input_lines(Some(&metadata)),
            vec![
                "issueId: ENG-1".to_string(),
                r#"labels: ["bug"]"#.to_string(),
                "enabled: true".to_string(),
                format!("body: {body}"),
            ]
        );
    }

    #[test]
    fn ignores_malformed_non_record_inputs() {
        assert!(permission_input_lines(None).is_empty());

        let string_input = meta_from_value(json!({ "input": "not an object" }));
        assert!(permission_input_lines(Some(&string_input)).is_empty());

        let array_input = meta_from_value(json!({ "input": ["not", "a", "record"] }));
        assert!(permission_input_lines(Some(&array_input)).is_empty());
    }

    #[test]
    fn builds_snapshot_and_dispatches_permission_decisions() {
        let recorded = Arc::new(Mutex::new(Vec::<PermissionDecision>::new()));
        let recorded_cb = Arc::clone(&recorded);
        let metadata = meta_from_value(json!({
            "input": { "command": "cargo test" }
        }));
        let request = PermissionRequest {
            id: permission::ID::parse("per_1").unwrap(),
            created: None,
            session_id: SessionID::parse("ses_1").unwrap(),
            action: "bash".to_string(),
            resources: vec!["/repo".to_string()],
            save: None,
            metadata: Some(metadata),
            source: None,
            message: Some("Run tests".to_string()),
        };

        let dock = SessionPermissionDock::new(SessionPermissionProps {
            request,
            responding: false,
            on_decide: Arc::new(move |reply| {
                recorded_cb.lock().unwrap().push(reply);
            }),
            translate: Some(Arc::new(|key| {
                if key == "settings.permissions.tool.bash.description" {
                    "Run shell commands".to_string()
                } else {
                    key.to_string()
                }
            })),
        });

        assert_eq!(
            dock.services().snapshot(),
            SessionPermissionSnapshot {
                action: "bash".to_string(),
                description: "Run shell commands".to_string(),
                message: Some("Run tests".to_string()),
                input: vec!["command: cargo test".to_string()],
                resources: vec!["/repo".to_string()],
                responding: false,
            }
        );

        dock.services().decide(PermissionDecision::Once);
        dock.services().decide(PermissionDecision::Always);
        dock.services().decide(PermissionDecision::Reject);
        assert_eq!(
            *recorded.lock().unwrap(),
            vec![
                PermissionDecision::Once,
                PermissionDecision::Always,
                PermissionDecision::Reject,
            ]
        );
    }
}
