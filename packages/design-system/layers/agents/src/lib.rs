//! Native entry points for the opt-in Agents Layer.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The A2UI Basic Catalog used by decision surfaces.
pub const DECISION_CATALOG_ID: &str =
    "https://a2ui.org/specification/v1_0/catalogs/basic/catalog.json";

/// A selectable answer and its display text.
#[derive(Debug, Deserialize)]
pub struct DecisionOption {
    pub id: String,
    pub label: String,
}

/// A host-owned component reference in an explicitly registered catalog.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionEvidence {
    pub catalog_id: String,
    pub component: String,
    pub reference: String,
}

/// A question, its choices, and the labels for the native decision controls.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub id: String,
    pub question: String,
    pub options: Vec<DecisionOption>,
    pub submit_label: String,
    pub notes_label: Option<String>,
    pub evidence: Option<DecisionEvidence>,
}

/// The user-confirmed answer, without the evidence displayed by the host.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DecisionReply {
    pub option_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

fn valid_identifier(value: &str) -> bool {
    let mut chars = value.bytes();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn valid_catalog(value: &str) -> bool {
    value != DECISION_CATALOG_ID
        && value.split_once(':').is_some_and(|(scheme, rest)| {
            let mut bytes = scheme.bytes();
            bytes
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic())
                && bytes.all(|c| c.is_ascii_alphanumeric() || b"+.-".contains(&c))
                && !rest.is_empty()
                && !rest.chars().any(char::is_whitespace)
        })
}

/// Build the same A2UI 1.0 surface projected by the TypeScript entry point.
pub fn create_decision_surface(decision: &Decision) -> Result<Value, &'static str> {
    let mut seen = std::collections::HashSet::new();
    if !valid_identifier(&decision.id)
        || decision.question.trim().is_empty()
        || decision.submit_label.trim().is_empty()
        || decision.options.len() < 2
        || decision
            .notes_label
            .as_ref()
            .is_some_and(|label| label.trim().is_empty())
        || decision.options.iter().any(|option| {
            option.id.trim().is_empty()
                || option.label.trim().is_empty()
                || !seen.insert(&option.id)
        })
    {
        return Err("A decision requires a stable ID, labels and at least two unique choices.");
    }
    let mut children = vec!["question"];
    let mut components =
        vec![json!({"id": "question", "component": "Text", "text": decision.question})];
    if let Some(evidence) = &decision.evidence {
        if !valid_catalog(&evidence.catalog_id)
            || !valid_identifier(&evidence.component)
            || evidence.reference.trim().is_empty()
        {
            return Err("Decision evidence requires a host catalog, component and reference.");
        }
        children.push("evidence");
        components.push(json!({
            "id": "evidence", "component": evidence.component,
            "@catalogId": evidence.catalog_id, "reference": evidence.reference,
        }));
    }
    children.push("choice");
    let options: Vec<Value> = decision
        .options
        .iter()
        .map(|option| json!({"value": option.id, "label": option.label}))
        .collect();
    components.push(json!({
        "id": "choice", "component": "ChoicePicker",
        "@accessibility": {"label": decision.question},
        "variant": "mutuallyExclusive", "options": options, "value": {"@path": "/choice"},
    }));
    let mut context = json!({"choice": {"@path": "/choice"}});
    let mut data_model = json!({"choice": []});
    if let Some(label) = &decision.notes_label {
        children.push("notes");
        components.push(json!({
            "id": "notes", "component": "TextField", "label": label,
            "variant": "longText", "value": {"@path": "/notes"},
        }));
        context["notes"] = json!({"@path": "/notes"});
        data_model["notes"] = json!("");
    }
    children.push("submit");
    components.insert(
        0,
        json!({"id": "root", "component": "Column", "children": children}),
    );
    components.push(json!({
        "id": "submit", "component": "Button", "child": "submit_label",
        "action": {"event": {"name": "submitDecision", "context": context}},
    }));
    components
        .push(json!({"id": "submit_label", "component": "Text", "text": decision.submit_label}));
    Ok(json!({
        "version": "1.0",
        "createSurface": {
            "surfaceId": decision.id, "catalogId": DECISION_CATALOG_ID,
            "components": components, "dataModel": data_model,
        },
    }))
}

/// Interpret a submitted action for the active decision.
pub fn read_decision_reply(decision: &Decision, event: &Value) -> Option<DecisionReply> {
    if event["surfaceId"].as_str() != Some(decision.id.as_str())
        || event["name"] != "submitDecision"
        || event["sourceComponentId"] != "submit"
    {
        return None;
    }
    let choices = event["context"]["choice"].as_array()?;
    let [choice] = choices.as_slice() else {
        return None;
    };
    let option_id = choice.as_str()?;
    if !decision.options.iter().any(|option| option.id == option_id) {
        return None;
    }
    let notes = match event["context"].get("notes") {
        None => None,
        Some(value) if decision.notes_label.is_some() => {
            let text = value.as_str()?.trim();
            (!text.is_empty()).then(|| text.to_owned())
        }
        Some(_) => return None,
    };
    Some(DecisionReply {
        option_id: option_id.to_owned(),
        notes,
    })
}

/// The state a native host renders for the decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecisionStatus {
    Editing,
    Submitting,
    Error,
    Submitted,
    Closed,
}

/// Draft and submission behavior shared with the web interaction contract.
pub struct DecisionInteraction<'a> {
    decision: &'a Decision,
    option_id: Option<String>,
    notes: String,
    status: DecisionStatus,
    attempt: u64,
}

impl<'a> DecisionInteraction<'a> {
    pub fn new(decision: &'a Decision) -> Self {
        Self {
            decision,
            option_id: None,
            notes: String::new(),
            status: DecisionStatus::Editing,
            attempt: 0,
        }
    }

    pub fn status(&self) -> DecisionStatus {
        self.status
    }

    pub fn option_id(&self) -> Option<&str> {
        self.option_id.as_deref()
    }

    pub fn notes(&self) -> &str {
        &self.notes
    }

    fn editable(&self) -> bool {
        matches!(self.status, DecisionStatus::Editing | DecisionStatus::Error)
    }

    pub fn select(&mut self, option_id: &str) {
        if self.editable()
            && self.option_id() != Some(option_id)
            && self
                .decision
                .options
                .iter()
                .any(|option| option.id == option_id)
        {
            self.option_id = Some(option_id.to_owned());
            self.status = DecisionStatus::Editing;
        }
    }

    pub fn edit_notes(&mut self, notes: &str) {
        if self.editable() && self.decision.notes_label.is_some() && self.notes != notes {
            notes.clone_into(&mut self.notes);
            self.status = DecisionStatus::Editing;
        }
    }

    /// Returns the answer and the attempt to correlate with the host's save result.
    pub fn begin_submission(&mut self) -> Option<(u64, DecisionReply)> {
        if !self.editable() {
            return None;
        }
        let option_id = self.option_id.clone()?;
        let notes = self.notes.trim();
        self.attempt += 1;
        self.status = DecisionStatus::Submitting;
        Some((
            self.attempt,
            DecisionReply {
                option_id,
                notes: (!notes.is_empty()).then(|| notes.to_owned()),
            },
        ))
    }

    /// Ignores the completion of an older attempt or a closed surface.
    pub fn finish_submission(&mut self, attempt: u64, saved: bool) {
        if self.status == DecisionStatus::Submitting && self.attempt == attempt {
            self.status = if saved {
                DecisionStatus::Submitted
            } else {
                DecisionStatus::Error
            };
        }
    }

    /// Retires the interaction and returns the attempt the host can cancel.
    pub fn close(&mut self) -> Option<u64> {
        let pending = self.status == DecisionStatus::Submitting;
        self.status = DecisionStatus::Closed;
        pending.then_some(self.attempt)
    }
}
