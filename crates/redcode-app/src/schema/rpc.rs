//! 1:1 port of `packages/schema/src/rpc.ts`.

use crate::schema::location;
use crate::schema::tool::ValueSchema;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

pub type ErrorMap = BTreeMap<String, ValueSchema>;
pub type PortableValueSchema = ValueSchema;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Method {
    pub input: ValueSchema,
    pub output: ValueSchema,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<ErrorMap>,
}

pub type PortableMethod = Method;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventDefinition {
    pub schema: ValueSchema,
}

pub type PortableEventDefinition = EventDefinition;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    pub id: String,
    pub methods: BTreeMap<String, Method>,
    pub events: BTreeMap<String, EventDefinition>,
}

pub type PortableDefinition = Definition;

/// Validates an RPC definition, rejecting any method error name starting with reserved `"rpc."`.
pub fn define(definition: Definition) -> Result<Definition> {
    for method in definition.methods.values() {
        if let Some(errors) = method.errors.as_ref()
            && let Some(reserved) = errors.keys().find(|name| name.starts_with("rpc."))
        {
            bail!(r#"RPC error names starting with "rpc." are reserved: {reserved}"#);
        }
    }
    Ok(definition)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Failure<T = String, D = Value> {
    pub r#type: T,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<D>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SystemErrorKind {
    #[serde(rename = "rpc.unavailable")]
    Unavailable,
    #[serde(rename = "rpc.method_not_found")]
    MethodNotFound,
    #[serde(rename = "rpc.invalid_input")]
    InvalidInput,
    #[serde(rename = "rpc.invalid_output")]
    InvalidOutput,
    #[serde(rename = "rpc.internal")]
    Internal,
}

pub type SystemError = Failure<SystemErrorKind, ()>;

pub type Input = Value;
pub type Output = Value;
pub type HandlerOutput = Value;
pub type ErrorName = String;
pub type HandlerErrorFor<D = Value> = Failure<String, D>;
pub type HandlerError = Failure<String, Value>;
pub type MethodErrorFor<D = Value> = Failure<String, D>;
pub type MethodError = Failure<String, Value>;
pub type ErrorArguments = (String, String, Option<Value>);
pub type ErrorFactory = fn(String, String, Option<Value>) -> HandlerError;
pub type EventInputData = Map<String, Value>;
pub type EventData = Map<String, Value>;
pub type EventInput = (String, EventInputData);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventPayload {
    pub r#type: String,
    pub data: EventData,
    pub location: location::Ref,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_reserved_rpc_error_prefix_and_accepts_valid_definitions() {
        let mut bad_errors = ErrorMap::new();
        bad_errors.insert("rpc.custom".into(), json!({ "type": "object" }));
        let mut methods = BTreeMap::new();
        methods.insert(
            "ping".into(),
            Method {
                input: json!({}),
                output: json!({}),
                errors: Some(bad_errors),
            },
        );
        let err = define(Definition {
            id: "demo".into(),
            methods,
            events: BTreeMap::new(),
        })
        .unwrap_err();
        assert!(err.to_string().contains("rpc.custom"));

        let ok = define(Definition {
            id: "demo".into(),
            methods: BTreeMap::new(),
            events: BTreeMap::new(),
        });
        assert!(ok.is_ok());
    }
}
