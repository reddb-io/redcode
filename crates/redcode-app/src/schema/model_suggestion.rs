//! 1:1 port of `packages/schema/src/model-suggestion.ts`.

use crate::schema::model;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::time::{SystemTime, UNIX_EPOCH};

/// Why a session was offered another model of its RedRouter connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    Vision,
    Tools,
    Context,
    ProviderErrors,
    Cheaper,
    Requested,
}

/// How the suggested model compares to the current one, as the router computed it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Delta {
    /// Price change in percent; negative is cheaper.
    pub price_pct: Option<f64>,
    /// Context tokens gained (negative: lost).
    pub context: Option<f64>,
    pub gained: Vec<String>,
    pub lost: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    pub code: String,
    pub detail: String,
}

/// A model the session could switch to: a model of the same router connection that the router called
/// usable when it was suggested. Nothing switches until the person accepts it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub trigger: Trigger,
    pub current: model::Ref,
    pub model: model::Ref,
    pub name: String,
    /// `model`, `combo` or `flat`, as the router lists it.
    pub kind: String,
    pub why: Vec<Reason>,
    pub why_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<Delta>,
    /// When the current model's exhausted quota resets, in epoch milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    Switch,
    Keep,
}

/// The session metadata key holding the pending suggestion and the triggers the person kept the model for.
pub const METADATA_KEY: &str = "modelSuggestion";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pending: Option<Info>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<Vec<Trigger>>,
}

pub type Stored = Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Answered {
    pub suggestion: Info,
    pub metadata: Map<String, Value>,
}

/// The suggestion state recorded on a session's metadata; empty when there is none or it is malformed.
pub fn read(metadata: Option<&Map<String, Value>>) -> State {
    let Some(raw) = metadata.and_then(|m| m.get(METADATA_KEY)) else {
        return State::default();
    };
    serde_json::from_value::<State>(raw.clone()).unwrap_or_default()
}

/// The session metadata with `suggestion` pending, or `None` when nothing changes: the person
/// kept the model for its trigger, or the same suggestion is already pending.
pub fn offer(metadata: Option<&Map<String, Value>>, suggestion: Info) -> Option<Map<String, Value>> {
    let state = read(metadata);
    if state
        .kept
        .as_ref()
        .is_some_and(|kept| kept.contains(&suggestion.trigger))
    {
        return None;
    }
    if let Some(pending) = &state.pending
        && pending.trigger == suggestion.trigger
        && pending.current.provider_id == suggestion.current.provider_id
        && pending.current.id == suggestion.current.id
        && pending.model.provider_id == suggestion.model.provider_id
        && pending.model.id == suggestion.model.id
    {
        return None;
    }
    Some(write(
        metadata,
        State {
            pending: Some(suggestion),
            kept: state.kept,
        },
    ))
}

/// Answers the pending suggestion: either answer drops it, and `keep` also stops its trigger for the
/// rest of the session. Returns the answered suggestion, whose `model` a client selects on `switch`,
/// and the metadata to record; `None` when nothing is pending.
pub fn answer(metadata: Option<&Map<String, Value>>, choice: Choice) -> Option<Answered> {
    let state = read(metadata);
    let suggestion = state.pending?;
    let kept = if choice == Choice::Keep {
        let mut next = state.kept.unwrap_or_default();
        if !next.contains(&suggestion.trigger) {
            next.push(suggestion.trigger);
        }
        Some(next)
    } else {
        state.kept
    };
    let next_metadata = write(metadata, State { pending: None, kept });
    Some(Answered {
        suggestion,
        metadata: next_metadata,
    })
}

fn write(metadata: Option<&Map<String, Value>>, state: State) -> Map<String, Value> {
    let mut out = metadata.cloned().unwrap_or_default();
    let encoded = serde_json::to_value(&state).unwrap_or(Value::Object(Map::new()));
    out.insert(METADATA_KEY.to_string(), encoded);
    out
}

/// The deltas of a suggestion in compact words, for the card: `price -45%`, `context +72K`,
/// `+vision`, `-pdf`. Unknown or zero changes are left out.
pub fn delta_parts(delta: Option<&Delta>) -> Vec<String> {
    let Some(delta) = delta else {
        return Vec::new();
    };
    let mut parts = Vec::new();
    if let Some(price_pct) = delta.price_pct
        && price_pct != 0.0
    {
        parts.push(format!("price {}%", signed(&format_js_number(price_pct))));
    }
    if let Some(context) = delta.context
        && context != 0.0
    {
        parts.push(format!("context {}", signed(&compact(context))));
    }
    for capability in &delta.gained {
        parts.push(format!("+{capability}"));
    }
    for capability in &delta.lost {
        parts.push(format!("-{capability}"));
    }
    parts
}

/// `quota until <time>` while the current model's quota is exhausted, for the card; `None`
/// when no reset is known or it has passed.
pub fn quota_text(suggestion: &Info, now_ms: Option<f64>) -> Option<String> {
    let now = now_ms.unwrap_or_else(current_epoch_ms);
    let until = suggestion.until?;
    if until <= now {
        return None;
    }
    Some(format!("quota until {}", clock(until, Some(now))))
}

/// A reset instant formatted as `HH:MM` when on the same calendar day as `now`, or `Mon D HH:MM` on another day.
pub fn clock(at_ms: f64, now_ms: Option<f64>) -> String {
    let now = now_ms.unwrap_or_else(current_epoch_ms);
    let (at_y, at_m, at_d, at_h, at_min) = utc_components(at_ms);
    let (now_y, now_m, now_d, _, _) = utc_components(now);
    let time = format!("{at_h:02}:{at_min:02}");
    if at_y == now_y && at_m == now_m && at_d == now_d {
        return time;
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS[(at_m.saturating_sub(1) as usize).min(11)];
    format!("{month} {at_d} {time}")
}

fn current_epoch_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// Civil date/time from epoch milliseconds using Howard Hinnant's algorithm.
fn utc_components(epoch_ms: f64) -> (i64, u32, u32, u32, u32) {
    let total_secs = (epoch_ms / 1000.0).floor() as i64;
    let days = total_secs.div_euclid(86_400);
    let secs_of_day = total_secs.rem_euclid(86_400);
    let hour = (secs_of_day / 3600) as u32;
    let minute = ((secs_of_day % 3600) / 60) as u32;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32, hour, minute)
}

fn signed(text: &str) -> String {
    if text.starts_with('-') {
        text.to_string()
    } else {
        format!("+{text}")
    }
}

fn compact(tokens: f64) -> String {
    let size = tokens.abs();
    let sign = if tokens < 0.0 { "-" } else { "" };
    if size >= 1_000_000.0 {
        return format!("{sign}{}M", format_js_number(round(size / 1_000_000.0)));
    }
    if size >= 1_000.0 {
        return format!("{sign}{}K", format_js_number(round(size / 1_000.0)));
    }
    format!("{sign}{}", format_js_number(size))
}

fn round(value: f64) -> f64 {
    ((value * 10.0) + 0.5).floor() / 10.0
}

fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn suggestion(trigger: Trigger, model_id: &str) -> Info {
        Info {
            trigger,
            current: model::Ref::parse("red-router/small").unwrap(),
            model: model::Ref::parse(&format!("red-router/{model_id}")).unwrap(),
            name: model_id.to_uppercase(),
            kind: "model".to_string(),
            why: vec![Reason {
                code: "vision".to_string(),
                detail: "supports vision".to_string(),
            }],
            why_text: "supports vision".to_string(),
            delta: Some(Delta {
                price_pct: Some(-45.0),
                context: Some(72_000.0),
                gained: vec!["vision".to_string()],
                lost: vec!["pdf".to_string()],
            }),
            until: None,
        }
    }

    #[test]
    fn offers_a_suggestion_on_the_session_metadata_and_keeps_the_other_keys() {
        let mut initial = Map::new();
        initial.insert("budget".to_string(), json!({ "maxTokens": 10 }));

        let metadata = offer(Some(&initial), suggestion(Trigger::Vision, "claude")).unwrap();
        assert_eq!(metadata.get("budget"), Some(&json!({ "maxTokens": 10 })));
        assert_eq!(
            read(Some(&metadata)).pending,
            Some(suggestion(Trigger::Vision, "claude"))
        );
    }

    #[test]
    fn does_not_offer_the_suggestion_already_pending_again() {
        let empty = Map::new();
        let metadata = offer(Some(&empty), suggestion(Trigger::Vision, "claude")).unwrap();
        assert!(offer(Some(&metadata), suggestion(Trigger::Vision, "claude")).is_none());

        let updated = offer(Some(&metadata), suggestion(Trigger::Vision, "gemini")).unwrap();
        assert_eq!(
            read(Some(&updated)).pending.map(|p| p.model.id),
            Some(model::ID::make("gemini"))
        );
    }

    #[test]
    fn switch_answers_the_pending_suggestion_with_the_model_to_select_and_drops_it() {
        let mut initial = Map::new();
        initial.insert("title".to_string(), json!("kept"));
        let offered = offer(Some(&initial), suggestion(Trigger::Cheaper, "claude")).unwrap();

        let answered = answer(Some(&offered), Choice::Switch).unwrap();
        assert_eq!(
            answered.suggestion.model,
            model::Ref::parse("red-router/claude").unwrap()
        );
        assert_eq!(answered.metadata.get("title"), Some(&json!("kept")));
        assert_eq!(read(Some(&answered.metadata)), State::default());
        // Switching does not silence the trigger: a later suggestion for it is offered again.
        assert!(offer(
            Some(&answered.metadata),
            suggestion(Trigger::Cheaper, "gemini")
        )
        .is_some());
    }

    #[test]
    fn keep_drops_the_suggestion_and_never_offers_its_trigger_again() {
        let empty = Map::new();
        let offered = offer(Some(&empty), suggestion(Trigger::Context, "claude")).unwrap();
        let answered = answer(Some(&offered), Choice::Keep).unwrap();
        assert_eq!(
            read(Some(&answered.metadata)),
            State {
                pending: None,
                kept: Some(vec![Trigger::Context]),
            }
        );
        assert!(offer(
            Some(&answered.metadata),
            suggestion(Trigger::Context, "gemini")
        )
        .is_none());
        assert!(offer(
            Some(&answered.metadata),
            suggestion(Trigger::Vision, "claude")
        )
        .is_some());
    }

    #[test]
    fn nothing_to_answer_without_a_pending_suggestion_and_malformed_state_reads_as_empty() {
        let empty = Map::new();
        assert!(answer(Some(&empty), Choice::Keep).is_none());

        let mut malformed = Map::new();
        malformed.insert(
            METADATA_KEY.to_string(),
            json!({ "pending": { "trigger": "nope" } }),
        );
        assert_eq!(read(Some(&malformed)), State::default());
    }

    #[test]
    fn describes_deltas_and_quota_resets_in_compact_words() {
        let s = suggestion(Trigger::Vision, "claude");
        assert_eq!(
            delta_parts(s.delta.as_ref()),
            vec!["price -45%", "context +72K", "+vision", "-pdf"]
        );
        assert_eq!(
            delta_parts(Some(&Delta {
                price_pct: None,
                context: Some(0.0),
                gained: Vec::new(),
                lost: Vec::new(),
            })),
            Vec::<String>::new()
        );

        let now = 1_765_368_000_000.0;
        let mut past = suggestion(Trigger::Vision, "claude");
        past.until = Some(now - 1.0);
        assert!(quota_text(&past, Some(now)).is_none());

        let mut future = suggestion(Trigger::Vision, "claude");
        future.until = Some(now + 60_000.0);
        let text = quota_text(&future, Some(now)).unwrap();
        assert!(text.starts_with("quota until "));
    }
}
