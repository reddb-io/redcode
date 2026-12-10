//! 1:1 port of `packages/schema/src/model.ts`.

use crate::schema::connection;
use crate::schema::event::{Definition, ephemeral, inventory};
use crate::schema::money;
use crate::schema::provider;
use crate::schema::router;
use serde::de;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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

pub struct Event;

impl Event {
    pub fn updated() -> Definition {
        ephemeral("model.updated", None, json!({}))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::updated()])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VariantID(pub String);

impl VariantID {
    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for VariantID {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for VariantID {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl fmt::Display for VariantID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ref {
    pub id: ID,
    #[serde(rename = "providerID")]
    pub provider_id: provider::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<VariantID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
}

impl Ref {
    pub fn parse(input: &str) -> Result<Self, String> {
        let Some(provider_end) = input.find('/') else {
            return Err(format!("Invalid model reference: {input}"));
        };
        if provider_end == 0 {
            return Err(format!("Invalid model reference: {input}"));
        }
        let provider_id = &input[..provider_end];
        let rest = &input[provider_end + 1..];
        let (id, variant) = match rest.find('#') {
            Some(idx) => (&rest[..idx], Some(&rest[idx + 1..])),
            None => (rest, None),
        };
        if id.is_empty()
            || provider_id.contains('#')
            || variant.is_some_and(|v| v.is_empty() || v.contains('#'))
        {
            return Err(format!("Invalid model reference: {input}"));
        }
        Ok(Self {
            provider_id: provider::ID::make(provider_id),
            id: ID::make(id),
            variant: variant.map(VariantID::make),
            connection: None,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Family(pub String);

impl Family {
    pub fn make(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Alpha,
    Beta,
    Deprecated,
    Active,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReasoningField(pub String);

impl ReasoningField {
    pub const REASONING: &'static str = "reasoning";
    pub const REASONING_CONTENT: &'static str = "reasoning_content";
    pub const REASONING_TEXT: &'static str = "reasoning_text";

    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MaxTokensField {
    #[serde(rename = "max_completion_tokens")]
    MaxCompletionTokens,
    #[serde(rename = "max_tokens")]
    MaxTokens,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compaction: Option<provider::Compaction>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Overlays {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Map<String, Value>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Compatibility {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_field: Option<ReasoningField>,
    /// Require every assistant message to include its reasoning field, even when empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_reasoning: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_tokens_field: Option<MaxTokensField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_finish_reason: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_assistant_after_tool: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_prompt_cache_key: Option<bool>,
    /// Whether native effort updates are accepted by this model's selected backend.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supports_effort_updates: Option<bool>,
    /// Whether the model accepts a forced tool choice (`required` or a named tool); overrides model-ID detection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forced_tool_choice: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub tools: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<bool>,
    pub input: Vec<String>,
    pub output: Vec<String>,
}

impl Default for Capabilities {
    fn default() -> Self {
        Self {
            tools: true,
            temperature: None,
            reasoning: None,
            input: vec!["text".to_string(), "image".to_string()],
            output: vec!["text".to_string()],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostTierType {
    Context,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CostTier {
    #[serde(rename = "type")]
    pub kind: CostTierType,
    pub size: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CostCache {
    pub read: money::USDPerMillionTokens,
    pub write: money::USDPerMillionTokens,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cost {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<CostTier>,
    pub input: money::USDPerMillionTokens,
    pub output: money::USDPerMillionTokens,
    pub cache: CostCache,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Variant {
    pub id: VariantID,
    #[serde(flatten)]
    pub overlays: Overlays,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogSdk {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aisdk: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opencodeai: Option<String>,
}

/// Catalog declarations are descriptive; SDK names do not authorize loading external code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogApi {
    #[serde(rename = "baseURL")]
    pub base_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sdk: Option<CatalogSdk>,
    pub capabilities: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Map<String, Value>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogRateDirection {
    Input,
    Output,
    Search,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UsdCurrency;

impl Serialize for UsdCurrency {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("USD")
    }
}

impl<'de> Deserialize<'de> for UsdCurrency {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        if s == "USD" {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!("expected USD currency, got {s}")))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositiveFinite(pub f64);

impl Serialize for PositiveFinite {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_f64(self.0)
    }
}

impl<'de> Deserialize<'de> for PositiveFinite {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = f64::deserialize(deserializer)?;
        if v.is_finite() && v > 0.0 {
            Ok(Self(v))
        } else {
            Err(de::Error::custom("expected finite number greater than 0"))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogRate {
    pub modality: String,
    pub direction: CatalogRateDirection,
    pub currency: UsdCurrency,
    pub unit: String,
    pub per: PositiveFinite,
    pub price: money::USD,
    pub details: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CatalogFormatV2;

impl Serialize for CatalogFormatV2 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(2)
    }
}

impl<'de> Deserialize<'de> for CatalogFormatV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let v = i64::deserialize(deserializer)?;
        if v == 2 {
            Ok(Self)
        } else {
            Err(de::Error::custom(format!("expected catalog format 2, got {v}")))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogModalities {
    pub input: Vec<String>,
    pub output: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub format: CatalogFormatV2,
    pub digest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    pub apis: BTreeMap<String, CatalogApi>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modalities: Option<CatalogModalities>,
    pub rates: Vec<CatalogRate>,
    /// Original pricing rules, including conditions, cache TTLs and multipliers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pricing: Option<Map<String, Value>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelTime {
    pub released: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelLimit {
    pub context: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<i64>,
    pub output: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub id: ID,
    #[serde(rename = "modelID")]
    pub model_id: ID,
    #[serde(rename = "providerID")]
    pub provider_id: provider::ID,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical: Option<provider::ID>,
    /// The underlying lab/model identity; the provider model id remains the executable route.
    #[serde(rename = "canonicalModelID", skip_serializing_if = "Option::is_none")]
    pub canonical_model_id: Option<ID>,
    /// Specialized model behavior, such as decision. Absent for generative models.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<Family>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<router::Upstream>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flat: Option<bool>,
    /// The ways a router serves a flat model id, in its policy order; the first available one serves it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offers: Option<Vec<router::Offer>>,
    /// The flat model id this model pins one offer of. Pickers list the flat model and show its offers instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_of: Option<ID>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<Compatibility>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<provider::Package>,
    #[serde(flatten)]
    pub overlays: Overlays,
    pub capabilities: Capabilities,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Catalog>,
    pub variants: Vec<Variant>,
    /// IDs of reasoning variants generated by a provider or catalog; authored variants stay separate.
    #[serde(rename = "reasoningVariantIDs", skip_serializing_if = "Option::is_none")]
    pub reasoning_variant_ids: Option<Vec<VariantID>>,
    pub time: ModelTime,
    pub cost: Vec<Cost>,
    pub status: Status,
    pub enabled: bool,
    pub limit: ModelLimit,
}

impl Info {
    pub fn default(provider_id: provider::ID, id: ID) -> Self {
        let name = id.0.clone();
        Self {
            id: id.clone(),
            model_id: id,
            provider_id,
            canonical: None,
            canonical_model_id: None,
            kind: None,
            family: None,
            name,
            upstream: None,
            via: None,
            aliases: None,
            flat: None,
            offers: None,
            pin_of: None,
            compatibility: None,
            package: None,
            overlays: Overlays::default(),
            capabilities: Capabilities::default(),
            catalog: None,
            variants: Vec::new(),
            reasoning_variant_ids: None,
            time: ModelTime { released: 0.0 },
            cost: Vec::new(),
            status: Status::Active,
            enabled: true,
            limit: ModelLimit {
                context: 200_000,
                input: None,
                output: 0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_model_references_with_optional_variants() {
        let variant = Ref::parse("openrouter/openai/gpt-5#high").unwrap();
        assert_eq!(variant.provider_id.as_str(), "openrouter");
        assert_eq!(variant.id.as_str(), "openai/gpt-5");
        assert_eq!(variant.variant.as_ref().map(|v| v.as_str()), Some("high"));

        let standard = Ref::parse("anthropic/claude-sonnet").unwrap();
        assert_eq!(standard.provider_id.as_str(), "anthropic");
        assert_eq!(standard.id.as_str(), "claude-sonnet");
        assert_eq!(standard.variant, None);
    }

    #[test]
    fn rejects_malformed_model_references() {
        for bad in [
            "gpt-5",
            "/model",
            "provider/",
            "provider/#high",
            "pro#vider/model",
            "openai/gpt-5#",
            "openai/gpt-5#high#extra",
        ] {
            assert!(Ref::parse(bad).is_err(), "expected error for {bad}");
        }
    }

    #[test]
    fn reasoning_field_accepts_suggested_and_custom_fields() {
        for field in [
            "reasoning",
            "reasoning_content",
            "reasoning_text",
            "vendor_reasoning",
        ] {
            let decoded: ReasoningField = serde_json::from_value(json!(field)).unwrap();
            assert_eq!(decoded.0, field);
        }
    }

    #[test]
    fn decodes_model_compatibility_overrides() {
        let empty: Compatibility = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, Compatibility::default());

        let raw = json!({
            "reasoningField": "vendor_reasoning",
            "requireReasoning": true,
            "maxTokensField": "max_completion_tokens",
            "requireFinishReason": false,
            "requireAssistantAfterTool": true,
        });
        let decoded: Compatibility = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&decoded).unwrap(), raw);
    }

    #[test]
    fn keeps_canonical_identity_separate_from_executable_provider_id() {
        let model = Info::default(
            provider::ID::make("vercel"),
            ID::make("typesafe-ai/jev"),
        );
        let mut decision = model.clone();
        decision.kind = Some("decision".to_string());
        decision.canonical_model_id = Some(ID::make("typesafe/jev-latest"));

        let encoded = serde_json::to_value(&decision).unwrap();
        let decoded: Info = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded.id, ID::make("typesafe-ai/jev"));
        assert_eq!(
            decoded.canonical_model_id,
            Some(ID::make("typesafe/jev-latest"))
        );
        assert_eq!(decoded.kind.as_deref(), Some("decision"));

        let base_encoded = serde_json::to_value(&model).unwrap();
        assert!(base_encoded.get("canonicalModelID").is_none());
    }

    #[test]
    fn preserves_routed_catalog_names_without_replacing_requested_model_id() {
        let model = Info::default(
            provider::ID::make("red-router"),
            ID::make("oc/gpt-6-astra"),
        );
        let mut routed = model.clone();
        routed.name = "GPT-6 Astra".to_string();
        routed.upstream = Some(router::Upstream {
            id: "opencode".to_string(),
            slug: Some("oc".to_string()),
            name: "OpenCode".to_string(),
            category: None,
            subscription: None,
        });
        routed.aliases = Some(vec!["opencode/gpt-6-astra".to_string()]);
        routed.via = Some("9Router".to_string());
        routed.flat = Some(false);

        let encoded = serde_json::to_value(&routed).unwrap();
        let decoded: Info = serde_json::from_value(encoded.clone()).unwrap();
        assert_eq!(decoded.id, model.id);
        assert_eq!(decoded.name, "GPT-6 Astra");
        assert_eq!(decoded.via.as_deref(), Some("9Router"));
        assert_eq!(decoded.flat, Some(false));
        assert!(serde_json::to_value(&model).unwrap().get("upstream").is_none());
    }

    #[test]
    fn provider_compaction_policy_is_a_typed_setting() {
        let mut model = Info::default(provider::ID::openai(), ID::make("gpt-5.4-mini"));
        model.overlays.settings = Some(Settings::default());
        let encoded = serde_json::to_value(&model).unwrap();
        assert_eq!(encoded.get("settings"), Some(&json!({})));

        let mut with_native = model.clone();
        with_native.overlays.settings = Some(Settings {
            compaction: Some(provider::Compaction::Native),
            extra: Map::new(),
        });
        let decoded: Info =
            serde_json::from_value(serde_json::to_value(&with_native).unwrap()).unwrap();
        assert_eq!(
            decoded.overlays.settings.as_ref().and_then(|s| s.compaction),
            Some(provider::Compaction::Native)
        );

        assert_eq!(
            serde_json::from_value::<provider::Compaction>(json!({ "type": "summary" })).unwrap(),
            provider::Compaction::Summary
        );
        assert!(
            serde_json::from_value::<provider::Compaction>(json!({ "type": "automatic" })).is_err()
        );
    }

    #[test]
    fn uses_practical_token_limits_for_unknown_models() {
        let model = Info::default(provider::ID::make("custom"), ID::make("gpt-5.6"));
        assert_eq!(
            model.limit,
            ModelLimit {
                context: 200_000,
                input: None,
                output: 0,
            }
        );
    }

    #[test]
    fn settings_preserves_provider_specific_model_options() {
        let decoded: Settings = serde_json::from_value(json!({ "providerOption": true })).unwrap();
        assert_eq!(decoded.extra.get("providerOption"), Some(&json!(true)));
    }

    #[test]
    fn catalog_accepts_and_encodes_only_v2_provenance() {
        let raw = json!({ "format": 2, "digest": "fixture", "apis": {}, "rates": [] });
        let catalog: Catalog = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&catalog).unwrap(), raw);

        for invalid in [json!(1), json!(0), json!(3), Value::Null] {
            let bad = json!({ "format": invalid, "digest": "fixture", "apis": {}, "rates": [] });
            assert!(serde_json::from_value::<Catalog>(bad).is_err());
        }
    }

    #[test]
    fn catalog_rate_validates_currency_and_positive_per() {
        let valid = json!({
            "modality": "text",
            "direction": "input",
            "currency": "USD",
            "unit": "tokens",
            "per": 1000000,
            "price": 2.5,
            "details": {}
        });
        assert!(serde_json::from_value::<CatalogRate>(valid).is_ok());

        let zero_per = json!({
            "modality": "text",
            "direction": "input",
            "currency": "USD",
            "unit": "tokens",
            "per": 0,
            "price": 2.5,
            "details": {}
        });
        assert!(serde_json::from_value::<CatalogRate>(zero_per).is_err());

        let wrong_currency = json!({
            "modality": "text",
            "direction": "input",
            "currency": "EUR",
            "unit": "tokens",
            "per": 1000,
            "price": 2.5,
            "details": {}
        });
        assert!(serde_json::from_value::<CatalogRate>(wrong_currency).is_err());
    }
}
