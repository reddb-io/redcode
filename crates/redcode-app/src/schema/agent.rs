//! 1:1 port of `packages/schema/src/agent.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::model;
use crate::schema::permission;
use crate::schema::provider;
use crate::schema::schema::PositiveInt;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ID(pub String);

impl ID {
    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ID {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for ID {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for ID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Name(pub String);

impl Name {
    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Name {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for Name {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

pub type Color = String;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Subagent,
    Primary,
    All,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub id: ID,
    pub name: Name,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<model::Ref>,
    pub request: provider::Request,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub mode: Mode,
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steps: Option<PositiveInt>,
    pub permissions: permission::Ruleset,
}

impl Info {
    pub fn default(id: ID) -> Self {
        let name = Name::make(id.0.clone());
        Self {
            id,
            name,
            model: None,
            request: provider::Request::default(),
            system: None,
            description: None,
            mode: Mode::Primary,
            hidden: false,
            color: None,
            steps: None,
            permissions: vec![
                permission::Rule {
                    action: "*".to_string(),
                    resource: "*".to_string(),
                    effect: permission::Effect::Allow,
                },
                permission::Rule {
                    action: "session_reference".to_string(),
                    resource: "*".to_string(),
                    effect: permission::Effect::Ask,
                },
                permission::Rule {
                    action: "external_directory".to_string(),
                    resource: "*".to_string(),
                    effect: permission::Effect::Ask,
                },
                // Opening a file or folder acts on the user's desktop, outside the agent's own work.
                permission::Rule {
                    action: "open".to_string(),
                    resource: "*".to_string(),
                    effect: permission::Effect::Ask,
                },
                permission::Rule {
                    action: "read".to_string(),
                    resource: "*.env".to_string(),
                    effect: permission::Effect::Ask,
                },
                permission::Rule {
                    action: "read".to_string(),
                    resource: "*.env.*".to_string(),
                    effect: permission::Effect::Ask,
                },
                permission::Rule {
                    action: "read".to_string(),
                    resource: "*.env.example".to_string(),
                    effect: permission::Effect::Allow,
                },
            ],
        }
    }
}

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral("agent.updated", None, json!({}))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_color_preserves_configured_colors_at_the_public_boundary() {
        let info_color: Color = "info".to_string();
        let custom_color: Color = "custom-color".to_string();
        assert_eq!(serde_json::to_value(&info_color).unwrap(), json!("info"));
        assert_eq!(
            serde_json::to_value(&custom_color).unwrap(),
            json!("custom-color")
        );
    }

    #[test]
    fn agent_info_default_sets_expected_permissions() {
        let info = Info::default(ID::make("build"));
        assert_eq!(info.id.as_str(), "build");
        assert_eq!(info.name.as_str(), "build");
        assert_eq!(info.mode, Mode::Primary);
        assert!(!info.hidden);
        assert_eq!(info.permissions.len(), 7);
        assert_eq!(info.permissions[0].action, "*");
        assert_eq!(info.permissions[0].effect, permission::Effect::Allow);
        assert_eq!(info.permissions[3].action, "open");
        assert_eq!(info.permissions[3].effect, permission::Effect::Ask);
        assert_eq!(info.permissions[6].resource, "*.env.example");
        assert_eq!(info.permissions[6].effect, permission::Effect::Allow);
    }
}
