//! Interactive form drafts & metadata helpers for `question`, `ask_form`, and `checkpoint` docks.

use redcode_client::{FormField, FormInfo};
use reddb_design_system_gpui::gpui::{
    App, AppContext as _, Context, Entity, Window, component::input::InputState,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Pure answer draft values (testable without GPUI window/entities).
#[derive(Clone, Debug, Default)]
pub struct FormDraftValues {
    pub strings: BTreeMap<String, String>,
    pub bools: BTreeMap<String, bool>,
    pub multiselects: BTreeMap<String, BTreeSet<String>>,
}

impl FormDraftValues {
    pub fn from_form(form: &FormInfo) -> Self {
        let mut draft = Self::default();
        for field in &form.fields {
            match field {
                FormField::String {
                    key,
                    default,
                    options,
                    ..
                } => {
                    if let Some(def) = default {
                        draft.strings.insert(key.clone(), def.clone());
                    } else if let Some(opts) = options
                        && let Some(first) = opts.first()
                    {
                        draft.strings.insert(key.clone(), first.value.clone());
                    }
                }
                FormField::Boolean { key, default, .. } => {
                    draft.bools.insert(key.clone(), default.unwrap_or(false));
                }
                FormField::Multiselect { key, default, .. } => {
                    let set = default
                        .clone()
                        .unwrap_or_default()
                        .into_iter()
                        .collect::<BTreeSet<_>>();
                    draft.multiselects.insert(key.clone(), set);
                }
                FormField::Number { key, default, .. } => {
                    if let Some(def) = default {
                        draft.strings.insert(key.clone(), def.to_string());
                    }
                }
                FormField::Integer { key, default, .. } => {
                    if let Some(def) = default {
                        draft.strings.insert(key.clone(), def.to_string());
                    }
                }
                FormField::External { .. } | FormField::Other => {}
            }
        }
        draft
    }

    pub fn build_answer(
        &self,
        form: &FormInfo,
        text_overrides: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, Value>, String> {
        let mut answer = BTreeMap::new();
        for field in &form.fields {
            if !field_is_visible(field, self, text_overrides) {
                continue;
            }
            match field {
                FormField::String {
                    key,
                    required,
                    options,
                    ..
                } => {
                    let typed = text_overrides
                        .get(key)
                        .map(|s| s.trim().to_owned())
                        .filter(|s| !s.is_empty());
                    let chosen = if options.as_ref().is_some_and(|o| !o.is_empty()) {
                        typed.or_else(|| self.strings.get(key).cloned())
                    } else {
                        typed.or_else(|| self.strings.get(key).cloned())
                    };
                    match chosen {
                        Some(val) if !val.is_empty() => {
                            answer.insert(key.clone(), json!(val));
                        }
                        _ if required.unwrap_or(false) => {
                            return Err(format!("Field '{}' is required.", field.label()));
                        }
                        _ => {}
                    }
                }
                FormField::Boolean { key, .. } => {
                    let val = self.bools.get(key).copied().unwrap_or(false);
                    answer.insert(key.clone(), json!(val));
                }
                FormField::Number { key, required, .. } => {
                    let raw = text_overrides
                        .get(key)
                        .or_else(|| self.strings.get(key))
                        .map(|s| s.trim())
                        .unwrap_or("");
                    if raw.is_empty() {
                        if required.unwrap_or(false) {
                            return Err(format!("Field '{}' is required.", field.label()));
                        }
                    } else {
                        let parsed: f64 = raw.parse().map_err(|_| {
                            format!("Field '{}' must be a valid number.", field.label())
                        })?;
                        answer.insert(key.clone(), json!(parsed));
                    }
                }
                FormField::Integer { key, required, .. } => {
                    let raw = text_overrides
                        .get(key)
                        .or_else(|| self.strings.get(key))
                        .map(|s| s.trim())
                        .unwrap_or("");
                    if raw.is_empty() {
                        if required.unwrap_or(false) {
                            return Err(format!("Field '{}' is required.", field.label()));
                        }
                    } else {
                        let parsed: i64 = raw.parse().map_err(|_| {
                            format!("Field '{}' must be a whole integer.", field.label())
                        })?;
                        answer.insert(key.clone(), json!(parsed));
                    }
                }
                FormField::Multiselect { key, required, .. } => {
                    let mut values: Vec<String> = self
                        .multiselects
                        .get(key)
                        .map(|s| s.iter().cloned().collect())
                        .unwrap_or_default();
                    if let Some(custom) = text_overrides.get(key) {
                        let trimmed = custom.trim();
                        if !trimmed.is_empty() && !values.iter().any(|v| v == trimmed) {
                            values.push(trimmed.to_owned());
                        }
                    }
                    if values.is_empty() && required.unwrap_or(false) {
                        return Err(format!(
                            "Select at least one option for '{}'.",
                            field.label()
                        ));
                    }
                    if !values.is_empty() {
                        answer.insert(key.clone(), json!(values));
                    }
                }
                FormField::External { .. } | FormField::Other => {}
            }
        }
        Ok(answer)
    }
}

/// Live GPUI draft wrapping pure values plus `InputState` entities for text/number/custom/note fields.
pub struct FormDraft {
    pub values: FormDraftValues,
    pub inputs: BTreeMap<String, Entity<InputState>>,
    pub checkpoint_note: Option<Entity<InputState>>,
}

impl FormDraft {
    pub fn new<V: 'static>(form: &FormInfo, window: &mut Window, cx: &mut Context<V>) -> Self {
        let values = FormDraftValues::from_form(form);
        let mut inputs = BTreeMap::new();

        for field in &form.fields {
            match field {
                FormField::String {
                    key,
                    placeholder,
                    default,
                    options,
                    custom,
                    ..
                } => {
                    let has_options = options.as_ref().is_some_and(|o| !o.is_empty());
                    if !has_options || custom.unwrap_or(false) {
                        let ph = placeholder.clone().unwrap_or_else(|| {
                            if has_options {
                                "Or type a custom answer…".into()
                            } else {
                                "Enter value…".into()
                            }
                        });
                        let def = if has_options {
                            String::new()
                        } else {
                            default.clone().unwrap_or_default()
                        };
                        let state = cx.new(|cx| {
                            InputState::new(window, cx)
                                .default_value(def)
                                .placeholder(ph)
                        });
                        inputs.insert(key.clone(), state);
                    }
                }
                FormField::Number { key, default, .. } => {
                    let def = default.map(|v| v.to_string()).unwrap_or_default();
                    let state = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(def)
                            .placeholder("Number…")
                    });
                    inputs.insert(key.clone(), state);
                }
                FormField::Integer { key, default, .. } => {
                    let def = default.map(|v| v.to_string()).unwrap_or_default();
                    let state = cx.new(|cx| {
                        InputState::new(window, cx)
                            .default_value(def)
                            .placeholder("Integer…")
                    });
                    inputs.insert(key.clone(), state);
                }
                FormField::Multiselect { key, custom, .. } if custom.unwrap_or(false) => {
                    let state = cx.new(|cx| {
                        InputState::new(window, cx).placeholder("Add custom option…")
                    });
                    inputs.insert(key.clone(), state);
                }
                _ => {}
            }
        }

        let checkpoint_note = if form.is_checkpoint() {
            Some(cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Optional reviewer note or requested changes…")
            }))
        } else {
            None
        };

        Self {
            values,
            inputs,
            checkpoint_note,
        }
    }

    pub fn build_answer(
        &self,
        form: &FormInfo,
        cx: &App,
    ) -> Result<BTreeMap<String, Value>, String> {
        let mut overrides = BTreeMap::new();
        for (key, entity) in &self.inputs {
            overrides.insert(key.clone(), entity.read(cx).value().to_string());
        }
        self.values.build_answer(form, &overrides)
    }

    pub fn checkpoint_note_text(&self, cx: &App) -> Option<String> {
        self.checkpoint_note
            .as_ref()
            .map(|e| e.read(cx).value().trim().to_owned())
            .filter(|s| !s.is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckpointDetails {
    pub summary: String,
    pub checklist: Vec<String>,
    pub files: Vec<String>,
}

pub fn extract_checkpoint_details(form: &FormInfo) -> CheckpointDetails {
    let summary = form
        .metadata
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or("Review the proposed action before continuing.")
        .to_owned();
    let checklist = form
        .metadata
        .get("checklist")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let files = form
        .metadata
        .get("files")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    CheckpointDetails {
        summary,
        checklist,
        files,
    }
}

/// Checks if a decision option carries `"recommended": true` in `form.metadata.options[key][value]`.
pub fn option_is_recommended(form: &FormInfo, field_key: &str, option_value: &str) -> bool {
    form.metadata
        .get("options")
        .and_then(|o| o.get(field_key))
        .and_then(|f| f.get(option_value))
        .and_then(|meta| meta.get("recommended"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Evaluates an optional `field.when` conditional visibility predicate against current form values.
pub fn field_is_visible(
    field: &FormField,
    values: &FormDraftValues,
    text_overrides: &BTreeMap<String, String>,
) -> bool {
    let Some(when) = field.when() else {
        return true;
    };
    let resolve = |k: &str| -> Value {
        if let Some(b) = values.bools.get(k) {
            return Value::Bool(*b);
        }
        if let Some(ms) = values.multiselects.get(k) {
            return Value::Array(ms.iter().map(|s| Value::String(s.clone())).collect());
        }
        if let Some(s) = text_overrides
            .get(k)
            .filter(|v| !v.trim().is_empty())
            .or_else(|| values.strings.get(k))
        {
            return Value::String(s.clone());
        }
        Value::Null
    };
    let eval_one = |cond: &Value| -> bool {
        let Some(obj) = cond.as_object() else {
            return true;
        };
        if let Some(fk) = obj
            .get("field")
            .or_else(|| obj.get("key"))
            .and_then(Value::as_str)
        {
            let cur = resolve(fk);
            // Match the service's field conditions when opening an Inbox form in a session.
            if let (Some(op), Some(expected)) = (obj.get("op").and_then(Value::as_str), obj.get("value")) {
                if cur.is_null() || !matches!(op, "eq" | "neq") {
                    return false;
                }
                let equal = match &cur {
                    Value::Array(items) => items.contains(expected),
                    Value::String(value) if expected.is_number() => {
                        value.trim().parse::<f64>().ok() == expected.as_f64()
                    }
                    _ => cur == *expected,
                };
                return equal == (op == "eq");
            }
            if let Some(eq) = obj.get("equals").or_else(|| obj.get("eq")).or_else(|| obj.get("value")) {
                return &cur == eq;
            }
            if let Some(neq) = obj.get("notEquals").or_else(|| obj.get("neq")) {
                return &cur != neq;
            }
            if let Some(arr) = obj.get("in").and_then(Value::as_array) {
                return arr.iter().any(|v| v == &cur);
            }
            if let Some(t) = obj.get("truthy").and_then(Value::as_bool) {
                let is_truthy = match &cur {
                    Value::Null => false,
                    Value::Bool(b) => *b,
                    Value::String(s) => !s.trim().is_empty(),
                    Value::Array(a) => !a.is_empty(),
                    _ => true,
                };
                return is_truthy == t;
            }
            return true;
        }
        // Fallback: direct { "other_key": expected_value } map
        obj.iter().all(|(k, expected)| {
            let cur = resolve(k);
            &cur == expected
        })
    };
    match when {
        Value::Array(list) => list.iter().all(eval_one),
        Value::Object(_) => eval_one(when),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use redcode_client::FormOption;

    #[test]
    fn builds_typed_answers_for_all_field_kinds() {
        let form = FormInfo {
            id: "frm_1".into(),
            session_id: "ses_1".into(),
            title: "Configure Deploy".into(),
            metadata: BTreeMap::new(),
            fields: vec![
                FormField::String {
                    key: "target".into(),
                    title: Some("Target".into()),
                    description: None,
                    required: Some(true),
                    placeholder: None,
                    default: Some("k8s".into()),
                    options: Some(vec![
                        FormOption {
                            value: "k8s".into(),
                            label: "Kubernetes".into(),
                            description: None,
                            tradeoff: None,
                            evidence: None,
                        },
                        FormOption {
                            value: "local".into(),
                            label: "Local".into(),
                            description: None,
                            tradeoff: None,
                            evidence: None,
                        },
                    ]),
                    custom: Some(true),
                    when: None,
                },
                FormField::Boolean {
                    key: "dry_run".into(),
                    title: Some("Dry run".into()),
                    description: None,
                    required: None,
                    default: Some(true),
                    when: None,
                },
                FormField::Integer {
                    key: "replicas".into(),
                    title: Some("Replicas".into()),
                    description: None,
                    required: Some(true),
                    default: Some(3),
                    when: None,
                },
                FormField::Multiselect {
                    key: "tags".into(),
                    title: Some("Tags".into()),
                    description: None,
                    required: Some(true),
                    options: vec![FormOption {
                        value: "arm64".into(),
                        label: "ARM64".into(),
                        description: None,
                        tradeoff: None,
                        evidence: None,
                    }],
                    custom: Some(true),
                    default: Some(vec!["arm64".into()]),
                    when: None,
                },
            ],
        };

        let draft = FormDraftValues::from_form(&form);
        let overrides = BTreeMap::from([("replicas".to_owned(), "8".to_owned())]);
        let answer = draft.build_answer(&form, &overrides).expect("valid answer");
        assert_eq!(answer.get("target"), Some(&json!("k8s")));
        assert_eq!(answer.get("dry_run"), Some(&json!(true)));
        assert_eq!(answer.get("replicas"), Some(&json!(8)));
        assert_eq!(answer.get("tags"), Some(&json!(["arm64"])));
    }

    #[test]
    fn session_conditions_honor_exclusions_and_selected_items() {
        let field: FormField = serde_json::from_value(json!({
            "key":"count", "type":"integer", "when":[
                {"key":"run","op":"neq","value":false},
                {"key":"checks","op":"eq","value":"unit"}
            ]
        })).unwrap();
        let mut values = FormDraftValues::default();
        let overrides = BTreeMap::new();
        values.multiselects.insert("checks".into(), BTreeSet::from(["unit".into()]));
        assert!(!field_is_visible(&field, &values, &overrides));
        values.bools.insert("run".into(), true);
        assert!(field_is_visible(&field, &values, &overrides));
        values.bools.insert("run".into(), false);
        assert!(!field_is_visible(&field, &values, &overrides));
    }

    #[test]
    fn extracts_checkpoint_checklist_and_files() {
        let mut meta = BTreeMap::new();
        meta.insert("kind".into(), json!("checkpoint"));
        meta.insert("summary".into(), json!("Ready to merge"));
        meta.insert("checklist".into(), json!(["Tests green", "Lint clean"]));
        meta.insert("files".into(), json!(["src/main.rs"]));
        let form = FormInfo {
            id: "frm_2".into(),
            session_id: "ses_1".into(),
            title: "Merge Gate".into(),
            metadata: meta,
            fields: vec![],
        };
        let details = extract_checkpoint_details(&form);
        assert_eq!(details.summary, "Ready to merge");
        assert_eq!(details.checklist.len(), 2);
        assert_eq!(details.files, vec!["src/main.rs"]);
    }
}
