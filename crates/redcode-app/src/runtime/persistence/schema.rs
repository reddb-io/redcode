//! 1:1 port of `packages/app/src/runtime/persistence/schema.ts`.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// A schema paired with a legacy pre-decode migration step (`Persistence.Migrated`).
pub struct Migrated<C, R> {
    pub current: C,
    pub read: R,
}

pub fn migrate<C, R>(current: C, read: R) -> Migrated<C, R> {
    Migrated { current, read }
}

/// Decodes a value with fallback on absent or invalid input (`Persistence.fallback`).
pub fn fallback<T>(
    value: Option<&Value>,
    decode: impl Fn(&Value) -> Option<T>,
    default: impl FnOnce() -> T,
) -> T {
    value
        .filter(|v| !v.is_null())
        .and_then(decode)
        .unwrap_or_else(default)
}

/// Decodes an optional value, returning `None` on absent or invalid input (`Persistence.optional`).
pub fn optional<T>(value: Option<&Value>, decode: impl Fn(&Value) -> Option<T>) -> Option<T> {
    value.filter(|v| !v.is_null()).and_then(decode)
}

/// Struct identity helper matching `Persistence.struct` at the value level.
pub fn struct_value(fields: Map<String, Value>) -> Value {
    Value::Object(fields)
}

/// Decodes a strict record map, falling back to an empty map if the input is not an object
/// or any entry fails validation (`Persistence.record`).
pub fn record<T>(
    value: Option<&Value>,
    decode_entry: impl Fn(&Value) -> Option<T>,
) -> BTreeMap<String, T> {
    let Some(Value::Object(map)) = value else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        match decode_entry(v) {
            Some(decoded) => {
                out.insert(k.clone(), decoded);
            }
            None => return BTreeMap::new(),
        }
    }
    out
}

/// Decodes a record map where each entry uses optional recovery (`Persistence.record(Persistence.optional(...))`).
pub fn record_optional<T>(
    value: Option<&Value>,
    decode_entry: impl Fn(&Value) -> Option<T>,
) -> BTreeMap<String, T> {
    let Some(Value::Object(map)) = value else {
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (k, v) in map {
        if let Some(decoded) = decode_entry(v) {
            out.insert(k.clone(), decoded);
        }
    }
    out
}

/// Decodes an array, keeping every valid item and discarding malformed ones (`Persistence.array`).
pub fn array<T>(value: Option<&Value>, decode_item: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items.iter().filter_map(decode_item).collect()
}

/// Recursively merges JSON objects onto `initial`, replacing arrays and primitives instead of merging indexes.
pub fn merge_json(initial: &Value, value: &Value) -> Value {
    match (initial, value) {
        (Value::Object(init_map), Value::Object(val_map)) => {
            let mut out = Map::new();
            for (k, init_v) in init_map {
                let merged = match val_map.get(k) {
                    Some(v) => merge_json(init_v, v),
                    None => init_v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            for (k, val_v) in val_map {
                if !out.contains_key(k) {
                    out.insert(k.clone(), val_v.clone());
                }
            }
            Value::Object(out)
        }
        (_, other) => other.clone(),
    }
}

/// Recovers a persisted value against `initial` defaults, running `decode` on the recovered tree
/// and falling back to `initial` if decoding still fails (`Persistence.withInitial`).
pub fn with_initial<T>(
    raw: &Value,
    initial: T,
    decode: impl Fn(&Value) -> Option<T>,
) -> T
where
    T: Serialize,
{
    let initial_json = serde_json::to_value(&initial).unwrap_or(Value::Object(Map::new()));
    let merged = merge_json(&initial_json, raw);
    decode(&merged).unwrap_or(initial)
}

/// Serde helper for `Persistence.optional`: missing, null, or invalid values decode as `None`.
pub fn de_optional_lossy<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }
    Ok(serde_json::from_value::<T>(value).ok())
}

/// Serde helper for `Persistence.optional(Schema.NullOr(T))`: distinguishes absent (`None`),
/// explicit `null` (`Some(None)`), valid `T` (`Some(Some(t))`), and invalid (recovers to `None`).
pub fn de_optional_nullable_lossy<'de, D, T>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(Some(None));
    }
    Ok(serde_json::from_value::<T>(value).ok().map(Some))
}

/// Serde helper for `Persistence.array`: non-arrays decode as `[]`, invalid elements are dropped.
pub fn de_array_lossy<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    Ok(array(Some(&value), |item| {
        serde_json::from_value::<T>(item.clone()).ok()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Appearance {
        width: f64,
        font: String,
    }

    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    struct Settings {
        enabled: bool,
        appearance: Appearance,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        variant: Option<Option<String>>,
    }

    fn decode_settings(raw: &Value, initial: &Settings) -> Settings {
        let obj = raw.as_object();
        let enabled = fallback(obj.and_then(|m| m.get("enabled")), Value::as_bool, || {
            initial.enabled
        });
        let app_obj = obj.and_then(|m| m.get("appearance")).and_then(Value::as_object);
        let appearance = Appearance {
            width: fallback(
                app_obj.and_then(|m| m.get("width")),
                |v| v.as_f64().filter(|n| n.is_finite()),
                || initial.appearance.width,
            ),
            font: fallback(
                app_obj.and_then(|m| m.get("font")),
                |v| v.as_str().map(str::to_string),
                || initial.appearance.font.clone(),
            ),
        };
        let variant = match obj.and_then(|m| m.get("variant")) {
            None => initial.variant.clone(),
            Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => initial.variant.clone(),
        };
        Settings {
            enabled,
            appearance,
            variant,
        }
    }

    #[test]
    fn initial_state_supplies_nested_defaults_without_hiding_valid_siblings() {
        let initial = Settings {
            enabled: true,
            appearance: Appearance {
                width: 240.0,
                font: "default".to_string(),
            },
            variant: Some(Some("high".to_string())),
        };

        assert_eq!(
            decode_settings(&json!({ "appearance": { "width": 300 } }), &initial),
            Settings {
                enabled: true,
                appearance: Appearance {
                    width: 300.0,
                    font: "default".to_string(),
                },
                variant: Some(Some("high".to_string())),
            }
        );

        assert_eq!(
            decode_settings(
                &json!({ "enabled": "false", "appearance": { "width": "wide", "font": "saved" }, "variant": null }),
                &initial
            ),
            Settings {
                enabled: true,
                appearance: Appearance {
                    width: 240.0,
                    font: "saved".to_string(),
                },
                variant: Some(None),
            }
        );

        assert_eq!(
            decode_settings(&json!({ "appearance": null }), &initial),
            initial
        );
    }

    #[test]
    fn legacy_migration_observes_missing_fields_before_initial_defaults_are_applied() {
        let migrate_legacy = |raw: &Value| -> Value {
            let Some(obj) = raw.as_object() else {
                return raw.clone();
            };
            let mut next = obj.clone();
            if !next.contains_key("mode")
                && let Some(expanded) = next.get("expanded").and_then(Value::as_bool)
            {
                next.insert(
                    "mode".to_string(),
                    json!(if expanded { "full" } else { "compact" }),
                );
            }
            Value::Object(next)
        };

        let decode = |raw: &Value| -> (String, bool) {
            let migrated = migrate_legacy(raw);
            let obj = migrated.as_object();
            let mode = fallback(
                obj.and_then(|m| m.get("mode")),
                |v| match v.as_str() {
                    Some("compact") => Some("compact".to_string()),
                    Some("full") => Some("full".to_string()),
                    _ => None,
                },
                || "compact".to_string(),
            );
            let enabled = fallback(obj.and_then(|m| m.get("enabled")), Value::as_bool, || true);
            (mode, enabled)
        };

        assert_eq!(
            decode(&json!({ "expanded": true, "enabled": false })),
            ("full".to_string(), false)
        );
        assert_eq!(
            decode(&json!({ "expanded": true, "mode": "compact" })),
            ("compact".to_string(), true)
        );
        assert_eq!(
            decode(&json!({ "expanded": true, "mode": "invalid" })),
            ("compact".to_string(), true)
        );
        assert_eq!(decode(&json!({ "expanded": true })), ("full".to_string(), true));
    }

    #[test]
    fn merge_json_replaces_arrays_rather_than_merging_indexes() {
        let init = json!({ "amount": 7, "items": ["initial"] });
        assert_eq!(
            merge_json(&init, &json!({ "amount": 12, "items": [] })),
            json!({ "amount": 12, "items": [] })
        );
        assert_eq!(
            merge_json(&init, &json!({ "items": ["saved"] })),
            json!({ "amount": 7, "items": ["saved"] })
        );
    }

    #[test]
    fn fallback_and_optional_and_record_and_array_recovery_match_ts() {
        let parse_num = |v: &Value| v.as_str()?.parse::<f64>().ok().filter(|n| n.is_finite());

        assert_eq!(fallback(None, parse_num, || 7.0), 7.0);
        assert_eq!(fallback(Some(&json!("invalid")), parse_num, || 7.0), 7.0);
        assert_eq!(fallback(Some(&json!("12")), parse_num, || 7.0), 12.0);

        assert_eq!(optional(None, parse_num), None);
        assert_eq!(optional(Some(&json!("invalid")), parse_num), None);
        assert_eq!(optional(Some(&json!("42")), parse_num), Some(42.0));

        // Strict record discards entire map if any entry fails.
        assert!(record(None, Value::as_bool).is_empty());
        assert!(record(Some(&json!([])), Value::as_bool).is_empty());
        assert!(record(Some(&json!({ "valid": true, "invalid": "true" })), Value::as_bool).is_empty());

        // Optional record keeps valid entries.
        let recovered =
            record_optional(Some(&json!({ "valid": true, "invalid": "true" })), Value::as_bool);
        assert_eq!(recovered.len(), 1);
        assert_eq!(recovered.get("valid"), Some(&true));

        // Array recovers and migrates individual entries.
        let migrated = array(
            Some(&json!(["old", { "name": "new" }, null, { "name": false }])),
            |item| {
                if let Some(s) = item.as_str() {
                    Some(s.to_string())
                } else {
                    item.get("name")?.as_str().map(str::to_string)
                }
            },
        );
        assert_eq!(migrated, vec!["old".to_string(), "new".to_string()]);
        assert!(array(None, |v| v.as_str().map(str::to_string)).is_empty());
        assert!(array(Some(&json!({})), |v| v.as_str().map(str::to_string)).is_empty());
    }
}
