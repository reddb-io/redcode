//! Shared Inbox field semantics for the native desktops. Keep drafts out of request payloads.
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub fields: Vec<Field>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub description: String,
    pub choices: Vec<(String, String)>,
    pub required: bool,
    pub kind: Kind,
    pub custom: bool,
    spec: Value,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Text,
    Number,
    Integer,
    Boolean,
    Multi,
}
#[derive(Clone, Default)]
pub struct Draft {
    pub selected: BTreeMap<String, Value>,
}
pub struct Projection {
    pub visible: Vec<usize>,
    pub answers: BTreeMap<String, Value>,
    pub error: Option<String>,
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

impl Question {
    pub fn parse(form: &Value) -> Option<Self> {
        // External authorization, secret storage and specialized decision flows
        // have their own session renderers. Never echo their defaults in a text box.
        if !matches!(
            form["metadata"]["kind"].as_str(),
            None | Some("question" | "ask_form" | "form")
        ) {
            return None;
        }
        let raw = form["fields"].as_array()?;
        if raw.is_empty() {
            return None;
        }
        let mut fields = Vec::new();
        let mut known = BTreeSet::new();
        for spec in raw {
            let key = spec["key"].as_str()?;
            if key.is_empty() || known.contains(key) || spec["hidden"] == true {
                return None;
            }
            let kind = match spec["type"].as_str()? {
                "string" => Kind::Text,
                "integer" => Kind::Integer,
                "number" => Kind::Number,
                "boolean" => Kind::Boolean,
                "multiselect" => Kind::Multi,
                _ => return None,
            };
            if !spec["when"].is_null() {
                for condition in spec["when"].as_array()? {
                    if !known.contains(condition["key"].as_str()?)
                        || !matches!(condition["op"].as_str(), Some("eq" | "neq"))
                        || condition["value"].is_null()
                    {
                        return None;
                    }
                }
            }
            known.insert(key);
            let mut choices = Vec::new();
            if !spec["options"].is_null() {
                for option in spec["options"].as_array()? {
                    let value = option["value"].as_str()?;
                    choices.push((
                        value.to_owned(),
                        option["label"].as_str().unwrap_or(value).to_owned(),
                    ));
                }
            }
            fields.push(Field {
                key: key.into(),
                label: spec["title"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(key)
                    .into(),
                description: string(&spec["description"]).into(),
                choices,
                required: spec["required"] == true,
                kind,
                custom: spec["custom"] == true,
                spec: spec.clone(),
            });
        }
        Some(Self { fields })
    }
    pub fn start(&self) -> Draft {
        let mut draft = Draft::default();
        for field in &self.fields {
            let initial = &field.spec["default"];
            if !initial.is_null() && (!field.input() || !field.choices.is_empty()) {
                draft.selected.insert(field.key.clone(), initial.clone());
            }
        }
        draft
    }
    pub fn project(&self, draft: &Draft, mut input: impl FnMut(usize) -> String) -> Projection {
        let mut result = Projection {
            visible: Vec::new(),
            answers: BTreeMap::new(),
            error: None,
        };
        for (i, field) in self.fields.iter().enumerate() {
            let conditions = field.spec["when"].as_array().into_iter().flatten();
            if !conditions.into_iter().all(|rule| {
                let Some(value) = result.answers.get(string(&rule["key"])) else {
                    return false;
                };
                let expected = &rule["value"];
                let equal = match value {
                    Value::Array(items) => items.contains(expected),
                    Value::Number(_) => value.as_f64() == expected.as_f64(),
                    _ => value == expected,
                };
                equal == (rule["op"] == "eq")
            }) {
                continue;
            }
            result.visible.push(i);
            let text = if field.input() {
                input(i)
            } else {
                String::new()
            };
            match field.read(draft, text.trim()) {
                Ok(Some(value)) => {
                    result.answers.insert(field.key.clone(), value);
                }
                Ok(None) if !field.required => {}
                Err(reason) => {
                    result
                        .error
                        .get_or_insert_with(|| format!("{} {reason}", field.label));
                }
                _ => {
                    result
                        .error
                        .get_or_insert_with(|| format!("{} is required.", field.label));
                }
            }
        }
        result
    }
}
impl Field {
    pub fn input(&self) -> bool {
        match self.kind {
            Kind::Text => self.choices.is_empty() || self.custom,
            Kind::Integer | Kind::Number => true,
            Kind::Multi => self.custom,
            Kind::Boolean => false,
        }
    }
    pub fn initial(&self) -> String {
        if !self.choices.is_empty() {
            return String::new();
        }
        match &self.spec["default"] {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        }
    }
    pub fn buttons(&self) -> Vec<(Value, String)> {
        if self.kind == Kind::Boolean {
            return vec![(json!(true), "Yes".into()), (json!(false), "No".into())];
        }
        self.choices
            .iter()
            .map(|(v, l)| (json!(v), l.clone()))
            .collect()
    }
    pub fn checked(&self, draft: &Draft, choice: &Value) -> bool {
        draft
            .selected
            .get(&self.key)
            .is_some_and(|v| v == choice || v.as_array().is_some_and(|arr| arr.contains(choice)))
    }
    pub fn choose(&self, draft: &mut Draft, choice: Value) {
        if self.kind == Kind::Multi {
            let list = draft
                .selected
                .entry(self.key.clone())
                .or_insert_with(|| json!([]));
            if let Some(list) = list.as_array_mut() {
                if list.contains(&choice) {
                    list.retain(|v| v != &choice)
                } else {
                    list.push(choice)
                }
            }
        } else if self.checked(draft, &choice) {
            draft.selected.remove(&self.key);
        } else {
            draft.selected.insert(self.key.clone(), choice);
        }
    }
    fn read(&self, draft: &Draft, text: &str) -> Result<Option<Value>, String> {
        let v = draft.selected.get(&self.key);
        let allowed = |s: &str| {
            self.custom || self.choices.is_empty() || self.choices.iter().any(|(key, _)| key == s)
        };
        let val = match self.kind {
            Kind::Boolean => return Ok(v.filter(|b| b.is_boolean()).cloned()),
            Kind::Multi => {
                let mut list = v.and_then(Value::as_array).cloned().unwrap_or_default();
                if !text.is_empty() && self.custom && !list.contains(&json!(text)) {
                    list.push(json!(text));
                }
                if list.is_empty() {
                    return Ok(None);
                }
                if !list.iter().all(|item| item.as_str().is_some_and(allowed)) {
                    return Err("contains an invalid choice.".into());
                }
                check_count(list.len(), &self.spec, "minItems", "maxItems", "selections")?;
                Value::Array(list)
            }
            Kind::Text => {
                let s = if text.is_empty() {
                    v.and_then(Value::as_str).unwrap_or_default()
                } else {
                    text
                };
                if s.is_empty() {
                    return Ok(None);
                }
                if !allowed(s) {
                    return Err("requires a listed option.".into());
                }
                check_count(
                    s.chars().count(),
                    &self.spec,
                    "minLength",
                    "maxLength",
                    "characters",
                )?;
                json!(s)
            }
            Kind::Integer | Kind::Number => {
                if text.is_empty() {
                    return Ok(None);
                }
                let n = if self.kind == Kind::Integer {
                    json!(text.parse::<i64>().map_err(|_| "must be a whole number.")?)
                } else {
                    json!(
                        text.parse::<f64>()
                            .ok()
                            .filter(|n| n.is_finite())
                            .ok_or("must be a finite number.")?
                    )
                };
                let value = n.as_f64().ok_or("is not a number.")?;
                if let Some(min) = self.spec["minimum"].as_f64()
                    && value < min
                {
                    return Err(format!("must be at least {min}."));
                }
                if let Some(max) = self.spec["maximum"].as_f64()
                    && value > max
                {
                    return Err(format!("must be at most {max}."));
                }
                n
            }
        };
        Ok(Some(val))
    }
}
fn check_count(n: usize, field: &Value, low: &str, high: &str, unit: &str) -> Result<(), String> {
    if let Some(min) = field[low].as_u64()
        && (n as u64) < min
    {
        return Err(format!("needs at least {min} {unit}."));
    }
    if let Some(max) = field[high].as_u64()
        && (n as u64) > max
    {
        return Err(format!("allows at most {max} {unit}."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_active_values_can_trigger_a_dependent_question() {
        let q=Question::parse(&json!({"fields":[
            {"type":"boolean","key":"ready"},
            {"type":"integer","key":"count","required":true,"minimum":1,"maximum":5,"when":[{"key":"ready","op":"neq","value":false}]},
            {"type":"string","key":"note","when":[{"key":"count","op":"eq","value":2}]}
        ]})).unwrap();
        let mut draft = q.start();
        assert_eq!(q.project(&draft, |_| "2".into()).visible, [0]);
        q.fields[0].choose(&mut draft, json!(true));
        assert!(q.project(&draft, |_| "6".into()).error.is_some());
        let full = q.project(
            &draft,
            |i| if i == 1 { "2".into() } else { "review".into() },
        );
        assert_eq!(full.visible, [0, 1, 2]);
        assert_eq!(full.answers["count"], json!(2));
        q.fields[0].choose(&mut draft, json!(false));
        let hidden = q.project(&draft, |_| "2".into());
        assert_eq!(hidden.visible, [0]);
        assert_eq!(hidden.answers.len(), 1);
        assert_eq!(hidden.answers["ready"], false);
    }
    #[test]
    fn typed_defaults_constraints_and_custom_choices() {
        let q=Question::parse(&json!({"fields":[
            {"key":"targets","type":"multiselect","required":true,"custom":true,"default":["a"],"minItems":2,"options":[{"value":"a","label":"A"}]},
            {"key":"scale","type":"number","when":[{"key":"targets","op":"eq","value":"a"},{"key":"targets","op":"neq","value":"b"}]},
            {"key":"mode","type":"string","options":[{"value":"a","label":"A"}],"required":true}
        ]})).unwrap();
        let mut d = q.start();
        assert!(q.project(&d, |_| String::new()).error.is_some());
        q.fields[2].choose(&mut d, json!("a"));
        let p = q.project(&d, |i| if i == 0 { "other".into() } else { "0.5".into() });
        assert_eq!(p.answers["targets"], json!(["a", "other"]));
        assert_eq!(p.answers["scale"], 0.5);
        assert!(p.error.is_none());
        assert!(q.project(&d, |_| "NaN".into()).error.is_some());
        assert_eq!(q.project(&d, |_| "b".into()).visible, [0, 2]);
    }
    #[test]
    fn reject_external_hidden_or_unknown_fields_as_a_whole() {
        for field in [
            json!({"type":"string","hidden":true}),
            json!({"type":"external"}),
            json!({"type":"future"}),
        ] {
            assert!(Question::parse(&json!({"fields":[field]})).is_none());
        }
        assert!(
            Question::parse(
                &json!({"metadata":{"kind":"vault"},"fields":[{"key":"secret","type":"string"}]})
            )
            .is_none()
        );
    }
}
