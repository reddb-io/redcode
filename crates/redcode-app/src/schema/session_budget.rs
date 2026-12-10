//! 1:1 port of `packages/schema/src/session-budget.ts`.

use crate::schema::cost_assessment;
use crate::schema::schema::{NonNegativeInt, PositiveInt};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<PositiveInt>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Totals {
    pub cost: f64,
    pub tokens: NonNegativeInt,
    pub unpriced: NonNegativeInt,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub limits: Limits,
    #[serde(rename = "override")]
    pub override_limits: Limits,
    pub spent: Totals,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_assessment: Option<cost_assessment::Summary>,
    pub exceeded: bool,
    pub unknown: bool,
    pub reason: String,
}

/// Optional nullable budget field update (distinguishes absent vs explicit `null` clear vs set).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<Option<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<Option<i64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_usd: Option<Option<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<Option<i64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_turns: Option<i64>,
}

pub type Parsed<T> = std::result::Result<T, String>;

pub const SEPARATORS: &str = "use a dot for decimals (2.50), or a comma with one or two digits (2,50); commas between thousands take three digits (1,000)";

static PLAIN_NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+(\.\d+)?$").unwrap());
static THOUSANDS_NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\d{1,3}(,\d{3})+(\.\d+)?$").unwrap());
static COMMA_DECIMAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+,\d{1,2}$").unwrap());
static TOKENS_INPUT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*?)\s*([km])?\s*(?:tokens?)?$").unwrap());

const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub fn parse_number(raw: &str) -> Parsed<f64> {
    let text = raw.trim();
    let normalized = if PLAIN_NUMBER.is_match(text) {
        Some(text.to_owned())
    } else if THOUSANDS_NUMBER.is_match(text) {
        Some(text.replace(',', ""))
    } else if COMMA_DECIMAL.is_match(text) {
        Some(text.replace(',', "."))
    } else {
        None
    };
    let Some(normalized) = normalized else {
        return Err(format!(r#""{text}" is not a number: {SEPARATORS}"#));
    };
    let Ok(value) = normalized.parse::<f64>() else {
        return Err(format!(r#""{text}" is not a number: {SEPARATORS}"#));
    };
    if !value.is_finite() || value <= 0.0 {
        return Err(format!(r#""{text}" must be more than zero"#));
    }
    Ok(value)
}

pub fn parse_cost(raw: &str) -> Parsed<f64> {
    let mut text = raw.trim();
    if let Some(rest) = text.strip_prefix('$') {
        text = rest.trim_start();
    }
    let lower = text.to_ascii_lowercase();
    if lower.ends_with("usd") {
        text = text[..text.len() - 3].trim_end();
    } else if lower.ends_with('$') {
        text = text[..text.len() - 1].trim_end();
    }
    if text.is_empty() {
        return Err("a cost needs an amount, such as $2.50".to_owned());
    }
    parse_number(text)
}

pub fn parse_tokens(raw: &str) -> Parsed<i64> {
    let trimmed = raw.trim();
    let caps = TOKENS_INPUT.captures(trimmed);
    let digits = caps.as_ref().and_then(|c| c.get(1)).map_or("", |m| m.as_str());
    if digits.is_empty() {
        return Err("a token limit needs an amount, such as 500k".to_owned());
    }
    let number = parse_number(digits)?;
    let suffix = caps
        .as_ref()
        .and_then(|c| c.get(2))
        .map(|m| m.as_str().to_ascii_lowercase());
    let scale = match suffix.as_deref() {
        Some("m") => 1_000_000.0,
        Some("k") => 1_000.0,
        _ => 1.0,
    };
    let value = (number * scale).floor() as i64;
    if value < 1 {
        return Err(format!(r#""{trimmed}" is less than one token"#));
    }
    Ok(value)
}

pub fn parse_turns(raw: &str) -> Parsed<i64> {
    let text = raw.trim();
    let all_digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let parsed = text.parse::<i64>().ok();
    match (all_digits, parsed) {
        (true, Some(value)) if (1..=MAX_SAFE_INTEGER).contains(&value) => Ok(value),
        _ => Err(format!(
            r#""{text}" is not a number of steps: use a whole number from 1"#
        )),
    }
}

pub fn parse(raw: &str) -> Parsed<Change> {
    let input = raw.trim().to_ascii_lowercase();
    if input.is_empty() {
        return Err("enter an amount such as $5, 200k tokens, or off".to_owned());
    }
    if input == "off" || input == "none" {
        return Ok(Change {
            max_cost_usd: Some(None),
            max_tokens: Some(None),
            max_turns: None,
        });
    }
    let words: Vec<&str> = input.split_whitespace().collect();
    let mut result = Change::default();
    let mut index = 0;
    while index < words.len() {
        let word = words[index];
        let next = words.get(index + 1).copied();
        if word.starts_with('$') || word.ends_with('$') || word.ends_with("usd") {
            let cost = parse_cost(word)?;
            result.max_cost_usd = Some(Some(cost));
            index += 1;
            continue;
        }
        if next.is_some_and(|n| n.starts_with("step") || n.starts_with("turn")) {
            let turns = parse_turns(word)?;
            result.max_turns = Some(turns);
            index += 2;
            continue;
        }
        if word.ends_with('k')
            || word.ends_with('m')
            || next.is_some_and(|n| n.starts_with("token"))
        {
            let tokens = parse_tokens(word)?;
            result.max_tokens = Some(Some(tokens));
            index += if next.is_some_and(|n| n.starts_with("token")) {
                2
            } else {
                1
            };
            continue;
        }
        if words.len() == 1 && !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()) {
            let turns = parse_turns(word)?;
            result.max_turns = Some(turns);
            index += 1;
            continue;
        }
        return Err(format!(
            r#""{word}" is not understood: write $5 for dollars, 200k tokens for tokens, or 30 steps"#
        ));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::cost_assessment::{Coverage, Info, Summary, SummaryStatus};
    use serde_json::json;

    #[test]
    fn parses_costs_tokens_turns_and_off() {
        assert_eq!(parse_cost("$2.50"), Ok(2.5));
        assert_eq!(parse_cost("2,50 usd"), Ok(2.5));
        assert_eq!(parse_tokens("500k"), Ok(500_000));
        assert_eq!(parse_tokens("1.5m tokens"), Ok(1_500_000));
        assert_eq!(parse_turns("30"), Ok(30));

        assert_eq!(
            parse("off"),
            Ok(Change {
                max_cost_usd: Some(None),
                max_tokens: Some(None),
                max_turns: None,
            })
        );
        assert_eq!(
            parse("$5 200k tokens 30 steps"),
            Ok(Change {
                max_cost_usd: Some(Some(5.0)),
                max_tokens: Some(Some(200_000)),
                max_turns: Some(30),
            })
        );
    }

    #[test]
    fn cost_assessment_provenance_and_view_round_trip_matches_ts_test() {
        let encoded = serde_json::to_value(Info {
            status: cost_assessment::CostStatus::Reported,
            reason: None,
            catalog_digest: None,
        })
        .unwrap();
        assert_eq!(encoded, json!({ "status": "reported" }));

        let decoded: Info = serde_json::from_value(json!({
            "status": "unknown",
            "reason": "missing-usage",
            "catalogDigest": "sha"
        }))
        .unwrap();
        assert_eq!(decoded.reason.as_deref(), Some("missing-usage"));
        assert_eq!(decoded.catalog_digest.as_deref(), Some("sha"));

        assert!(
            serde_json::from_value::<Coverage>(json!({
                "reported": 0,
                "estimated": 0,
                "unknown": 0,
                "legacy": 0
            }))
            .is_ok()
        );
        assert!(
            serde_json::from_value::<Coverage>(json!({
                "reported": -1,
                "estimated": 0,
                "unknown": 0,
                "legacy": 0
            }))
            .is_err()
        );
        assert!(
            serde_json::from_value::<Coverage>(json!({
                "reported": 0,
                "estimated": 0.5,
                "unknown": 0,
                "legacy": 0
            }))
            .is_err()
        );
        assert!(serde_json::from_value::<Info>(json!({ "status": "billed" })).is_err());

        let base = json!({
            "limits": {},
            "override": {},
            "spent": { "cost": 0.0, "tokens": 0, "unpriced": 0 },
            "exceeded": false,
            "unknown": false,
            "reason": ""
        });
        let encoded_view = serde_json::to_value(View::default()).unwrap();
        assert_eq!(encoded_view, base);

        for (wire, expected) in [
            ("empty", SummaryStatus::Empty),
            ("reported", SummaryStatus::Reported),
            ("estimated", SummaryStatus::Estimated),
            ("unknown", SummaryStatus::Unknown),
            ("legacy", SummaryStatus::Legacy),
        ] {
            let mut v = base.clone();
            v["costAssessment"] = json!({ "status": wire });
            let parsed: View = serde_json::from_value(v).unwrap();
            assert_eq!(parsed.cost_assessment, Some(Summary { status: expected }));
        }
        assert!(serde_json::from_value::<Summary>(json!({ "status": "billed" })).is_err());
    }
}
