//! 1:1 port of `packages/schema/src/vault.ts`.

use crate::schema::rpc::{self, Definition as RpcDefinition, Method};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;

/// A stored secret as every listing shows it: name, kind and allowed destinations, never its value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub kind: String,
    pub created: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormRequest {
    pub kind: String,
    pub name: String,
    pub purpose: String,
}

pub const FORM_KIND: &str = "vault";
pub const FORM_FIELD: &str = "value";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Imported {
    pub names: Vec<String>,
    pub skipped: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unreadable: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedEntry {
    pub name: String,
    pub kind: String,
}

pub type Moved = Vec<MovedEntry>;

/// The text the model reads and writes in place of a stored value.
pub fn reference(name: &str) -> String {
    format!("{{vault:{name}}}")
}

/// `name` as a reference can carry it: lowercase letters, digits and single dashes, at most 64
/// characters, so `GITHUB_TOKEN` becomes `github-token`. Empty when nothing usable is left.
pub fn sanitize(name: &str) -> String {
    let mut out = String::with_capacity(name.len().min(64));
    let mut prev_dash = false;
    for ch in name.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() {
            out.push(lower);
            prev_dash = false;
        } else if !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    let capped: String = trimmed.chars().take(64).collect();
    capped.trim_end_matches('-').to_owned()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestrictedState {
    Sensitive,
    Withheld,
}

pub type Restricted = BTreeMap<String, RestrictedState>;

/// What every later provider request carries in place of a withheld message.
pub const WITHHELD: &str = "[message withheld: restricted content]";

pub fn definition() -> RpcDefinition {
    let mut methods = BTreeMap::new();
    methods.insert(
        "list".into(),
        Method {
            input: json!({ "type": "object", "properties": { "sessionID": { "type": "string" } }, "required": ["sessionID"] }),
            output: json!({ "type": "array" }),
            errors: None,
        },
    );
    methods.insert(
        "forget".into(),
        Method {
            input: json!({ "type": "object", "properties": { "sessionID": { "type": "string" }, "name": { "type": "string" } }, "required": ["sessionID", "name"] }),
            output: json!({ "type": "boolean" }),
            errors: None,
        },
    );
    methods.insert(
        "set".into(),
        Method {
            input: json!({ "type": "object", "properties": { "sessionID": { "type": "string" }, "name": { "type": "string" }, "value": { "type": "string" } }, "required": ["name", "value"] }),
            output: json!({ "type": "string" }),
            errors: None,
        },
    );
    methods.insert(
        "import".into(),
        Method {
            input: json!({ "type": "object", "properties": { "sessionID": { "type": "string" }, "path": { "type": "string" } }, "required": ["path"] }),
            output: json!({ "type": "object" }),
            errors: None,
        },
    );
    methods.insert(
        "withhold".into(),
        Method {
            input: json!({ "type": "object", "properties": { "sessionID": { "type": "string" }, "messageID": { "type": "string" } }, "required": ["sessionID", "messageID"] }),
            output: json!({ "type": "boolean" }),
            errors: None,
        },
    );
    rpc::define(RpcDefinition {
        id: "redcode.vault".into(),
        methods,
        events: BTreeMap::new(),
    })
    .expect("valid static redcode.vault RPC definition")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_secret_names_and_formats_vault_references() {
        assert_eq!(sanitize("GITHUB_TOKEN"), "github-token");
        assert_eq!(sanitize("  --My!!Key-- "), "my-key");
        assert_eq!(sanitize("!!!"), "");
        assert_eq!(reference("github-token"), "{vault:github-token}");
        assert_eq!(definition().id, "redcode.vault");
    }
}
