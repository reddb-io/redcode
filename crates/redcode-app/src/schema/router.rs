//! 1:1 port of `packages/schema/src/router.ts`.

use crate::schema::event::{self, Definition, ephemeral, inventory};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "red-router")]
    RedRouter,
    #[serde(rename = "9router")]
    NineRouter,
    #[serde(rename = "none")]
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Feature {
    Capabilities,
    Systemone,
    Combos,
    Decision,
    Hint,
    TokenSaver,
    SessionAffinity,
    ServedModel,
    Cost,
    StreamUsageCost,
    Catalog,
    Reasoning,
    ReasoningAuto,
    ReasoningApplies,
    HintSignals,
    Recommendations,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemOneDetection {
    pub available: bool,
    pub models: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    pub kind: Kind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(rename = "instanceID", skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_version: Option<String>,
    pub features: Vec<Feature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_one: Option<SystemOneDetection>,
    pub checked_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyRole {
    Standard,
    Admin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConnectionKind {
    #[serde(rename = "red-router")]
    RedRouter,
    #[serde(rename = "9router")]
    NineRouter,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub kind: ConnectionKind,
    #[serde(rename = "instanceID", skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<KeyRole>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mcp: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Upstream {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdFormat {
    Prefixed,
    Flat,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hop {
    pub slug: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OfferPrice {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    pub id: String,
    #[serde(rename = "pinID", skip_serializing_if = "Option::is_none")]
    pub pin_id: Option<String>,
    pub provider: Upstream,
    pub via: Vec<Hop>,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price: Option<OfferPrice>,
    pub free: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variant {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecommendationProvider {
    pub slug: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recommendation {
    pub id: String,
    pub name: String,
    pub provider: RecommendationProvider,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recommendations {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Recommendation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Recommendation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub systemone: Option<Recommendation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vision: Option<Recommendation>,
}

pub fn catalog_updated() -> Definition {
    ephemeral(
        "provider.catalog.updated",
        None,
        json!({
            "providerID": "string",
            "name": "string",
            "added": "number",
            "removed": "number",
            "renamed": "number"
        }),
    )
}

pub struct Event;

impl Event {
    pub fn catalog_updated() -> Definition {
        catalog_updated()
    }

    pub fn definitions() -> Vec<event::Definition> {
        inventory(vec![catalog_updated()])
    }
}

fn known_hop_name(slug: &str) -> Option<&'static str> {
    match slug {
        "red" | "red-router" => Some("RedRouter"),
        "9router" => Some("9Router"),
        _ => None,
    }
}

/// The display name of a router hop segment, e.g. `RedRouter` for `red-router`.
pub fn hop_name(slug: &str) -> String {
    known_hop_name(slug).unwrap_or(slug).to_owned()
}

pub const HOP_SEPARATOR: &str = " » ";
pub const HOP_SEPARATOR_COMPACT: &str = "»";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedRoute {
    pub hops: Vec<String>,
    pub provider: Option<String>,
    pub model: String,
}

/// A routed model id split into the routers it passes through (`hops`, outermost first),
/// the upstream provider that serves it and the id that provider knows it by.
pub fn route(id: &str) -> ParsedRoute {
    let segments: Vec<&str> = id.split('/').collect();
    let upstream = segments
        .iter()
        .enumerate()
        .position(|(index, segment)| {
            index == segments.len() - 1 || known_hop_name(segment).is_none()
        })
        .unwrap_or(0);
    let rest = &segments[upstream..];
    ParsedRoute {
        hops: segments[..upstream].iter().map(|s| (*s).to_owned()).collect(),
        provider: (rest.len() > 1).then(|| rest[0].to_owned()),
        model: if rest.len() > 1 {
            rest[1..].join("/")
        } else {
            rest.first().copied().unwrap_or(id).to_owned()
        },
    }
}

pub trait RoutedModel {
    fn id(&self) -> &str;
    fn flat(&self) -> bool {
        false
    }
    fn offers(&self) -> &[Offer] {
        &[]
    }
}

pub fn lead_offer(offers: &[Offer]) -> Option<&Offer> {
    offers
        .iter()
        .find(|offer| offer.available)
        .or_else(|| offers.first())
}

pub fn route_of<M: RoutedModel>(model: &M) -> ParsedRoute {
    if !model.flat() {
        return route(model.id());
    }
    match lead_offer(model.offers()) {
        Some(lead) => route(&lead.id),
        None => ParsedRoute {
            hops: Vec::new(),
            provider: None,
            model: model.id().to_owned(),
        },
    }
}

pub trait PickerModel {
    fn id(&self) -> &str;
    fn provider_id(&self) -> &str;
    fn pin_of(&self) -> Option<&str> {
        None
    }
    fn offers(&self) -> &[Offer] {
        &[]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OfferEntry<'a, M> {
    pub offer: &'a Offer,
    pub lead: bool,
    pub model: Option<&'a M>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OfferGroup<'a, M> {
    pub model: &'a M,
    pub offers: Vec<OfferEntry<'a, M>>,
}

/// A model list as a picker shows it: a model that pins one offer of a flat model (`pin_of`)
/// leaves the list and returns among that flat model's offers, in the router's policy order.
pub fn offer_groups<M: PickerModel>(models: &[M]) -> Vec<OfferGroup<'_, M>> {
    let key = |provider_id: &str, id: &str| format!("{provider_id}\0{id}");
    let listed: HashSet<String> = models
        .iter()
        .map(|m| key(m.provider_id(), m.id()))
        .collect();
    let pinned: HashMap<String, &M> = models
        .iter()
        .filter(|m| m.pin_of().is_some_and(|p| !p.is_empty()))
        .map(|m| (key(m.provider_id(), m.id()), m))
        .collect();

    models
        .iter()
        .filter(|model| {
            model
                .pin_of()
                .filter(|p| !p.is_empty())
                .is_none_or(|target| !listed.contains(&key(model.provider_id(), target)))
        })
        .map(|model| {
            let offers_slice = model.offers();
            let lead_idx = offers_slice
                .iter()
                .position(|o| o.available)
                .or_else(|| (!offers_slice.is_empty()).then_some(0));
            let offers = offers_slice
                .iter()
                .enumerate()
                .map(|(idx, offer)| {
                    let pinned_model = offer
                        .pin_id
                        .as_deref()
                        .filter(|p| !p.is_empty())
                        .and_then(|pin_id| pinned.get(&key(model.provider_id(), pin_id)).copied());
                    OfferEntry {
                        offer,
                        lead: Some(idx) == lead_idx,
                        model: pinned_model,
                    }
                })
                .collect();
            OfferGroup { model, offers }
        })
        .collect()
}

/// An offer's route in words: the routers it passes through, then its provider (`RedRouter » OpenCode Zen`).
pub fn offer_route(offer: &Offer) -> String {
    let mut parts: Vec<&str> = offer.via.iter().map(|hop| hop.name.as_str()).collect();
    parts.push(&offer.provider.name);
    parts.join(HOP_SEPARATOR)
}

/// A route in words: the routers joined by `HOP_SEPARATOR`, then the upstream and the model.
pub fn route_name(routers: &[&str], upstream: Option<&str>, model: &str) -> String {
    let chain = routers.join(HOP_SEPARATOR);
    let path = match (chain.is_empty(), upstream.filter(|u| !u.is_empty())) {
        (false, Some(up)) => format!("{chain}{HOP_SEPARATOR}{up}"),
        (false, None) => chain,
        (true, Some(up)) => up.to_owned(),
        (true, None) => String::new(),
    };
    if path.is_empty() {
        model.to_owned()
    } else {
        format!("{path} · {model}")
    }
}

/// JEV evaluators use the typed S1 protocol; Jev Router is a generative chat router.
pub fn is_jev_evaluator(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    let model = lower.rsplit('/').next().unwrap_or("");
    let is_jev = model == "jev" || model.starts_with("jev-") || model.starts_with("jev.");
    let is_router = model == "jev-router"
        || model.starts_with("jev-router-")
        || model.starts_with("jev-router.");
    is_jev && !is_router
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemOneEndpoint {
    Systemone,
    Decisions,
}

/// Normalize the decision endpoint announced by a router, preserving its chosen alias.
pub fn system_one_endpoint(value: Option<&str>) -> Option<SystemOneEndpoint> {
    let raw = value?;
    let trimmed = raw.strip_prefix('/').unwrap_or(raw);
    let endpoint = trimmed.strip_prefix("v1/").unwrap_or(trimmed);
    match endpoint {
        "systemone" => Some(SystemOneEndpoint::Systemone),
        "decisions" => Some(SystemOneEndpoint::Decisions),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct TestModel {
        id: String,
        provider_id: String,
        pin_of: Option<String>,
        offers: Vec<Offer>,
    }

    impl PickerModel for TestModel {
        fn id(&self) -> &str {
            &self.id
        }
        fn provider_id(&self) -> &str {
            &self.provider_id
        }
        fn pin_of(&self) -> Option<&str> {
            self.pin_of.as_deref()
        }
        fn offers(&self) -> &[Offer] {
            &self.offers
        }
    }

    fn make_offer(id: &str, available: bool, pin_id: Option<&str>) -> Offer {
        let head = id.split('/').next().unwrap_or(id);
        Offer {
            id: id.into(),
            pin_id: pin_id.map(str::to_owned),
            provider: Upstream {
                id: head.into(),
                name: head.into(),
                ..Upstream::default()
            },
            via: Vec::new(),
            available,
            price: None,
            free: false,
        }
    }

    #[test]
    fn lists_pinned_models_among_their_flat_models_offers_instead_of_as_rows_of_their_own() {
        let flat = TestModel {
            id: "anthropic/claude-sonnet-4-5".into(),
            provider_id: "red-router".into(),
            pin_of: None,
            offers: vec![
                make_offer("zen/claude-sonnet-4-5", false, Some("zen@claude-sonnet-4-5")),
                make_offer(
                    "bedrock/claude-sonnet-4-5",
                    true,
                    Some("bedrock@claude-sonnet-4-5"),
                ),
                make_offer("vertex/claude-sonnet-4-5", true, None),
            ],
        };
        let zen = TestModel {
            id: "zen@claude-sonnet-4-5".into(),
            provider_id: "red-router".into(),
            pin_of: Some(flat.id.clone()),
            offers: Vec::new(),
        };
        let bedrock = TestModel {
            id: "bedrock@claude-sonnet-4-5".into(),
            provider_id: "red-router".into(),
            pin_of: Some(flat.id.clone()),
            offers: Vec::new(),
        };
        let other = TestModel {
            id: "gpt-6".into(),
            provider_id: "openai".into(),
            pin_of: None,
            offers: Vec::new(),
        };

        let models = [flat, zen, bedrock, other];
        let groups = offer_groups(&models);

        let ids: Vec<&str> = groups.iter().map(|g| g.model.id.as_str()).collect();
        assert_eq!(ids, vec!["anthropic/claude-sonnet-4-5", "gpt-6"]);
        let offers: Vec<(&str, Option<&str>, bool)> = groups[0]
            .offers
            .iter()
            .map(|e| (e.offer.id.as_str(), e.model.map(|m| m.id.as_str()), e.lead))
            .collect();
        assert_eq!(
            offers,
            vec![
                ("zen/claude-sonnet-4-5", Some("zen@claude-sonnet-4-5"), false),
                (
                    "bedrock/claude-sonnet-4-5",
                    Some("bedrock@claude-sonnet-4-5"),
                    true
                ),
                ("vertex/claude-sonnet-4-5", None, false),
            ]
        );
        assert!(groups[1].offers.is_empty());
    }

    #[test]
    fn keeps_a_pinned_model_listed_when_its_flat_model_is_not_in_the_list() {
        let pinned = [TestModel {
            id: "zen@claude-sonnet-4-5".into(),
            provider_id: "red-router".into(),
            pin_of: Some("anthropic/claude-sonnet-4-5".into()),
            offers: Vec::new(),
        }];
        let ids: Vec<&str> = offer_groups(&pinned)
            .iter()
            .map(|g| g.model.id.as_str())
            .collect();
        assert_eq!(ids, vec!["zen@claude-sonnet-4-5"]);
    }

    #[test]
    fn resolves_pins_only_within_the_flat_models_provider() {
        let models = [
            TestModel {
                id: "jev-1.13".into(),
                provider_id: "red-router".into(),
                pin_of: None,
                offers: vec![make_offer("zen/jev-1.13", true, Some("zen@jev-1.13"))],
            },
            TestModel {
                id: "zen@jev-1.13".into(),
                provider_id: "9router".into(),
                pin_of: Some("jev-1.13".into()),
                offers: Vec::new(),
            },
        ];
        let groups = offer_groups(&models);
        let ids: Vec<&str> = groups.iter().map(|g| g.model.id.as_str()).collect();
        assert_eq!(ids, vec!["jev-1.13", "zen@jev-1.13"]);
        assert!(groups[0].offers[0].model.is_none());
    }

    #[test]
    fn names_the_routers_an_offer_passes_through_before_its_provider() {
        let mut chained = make_offer("red-router/zen/jev-1.13", true, None);
        chained.provider = Upstream {
            id: "zen".into(),
            name: "OpenCode Zen".into(),
            ..Upstream::default()
        };
        chained.via = vec![Hop {
            slug: "red-router".into(),
            name: "RedRouter".into(),
        }];
        assert_eq!(offer_route(&chained), "RedRouter » OpenCode Zen");

        let mut direct = make_offer("zen/jev-1.13", true, None);
        direct.provider = Upstream {
            id: "zen".into(),
            name: "OpenCode Zen".into(),
            ..Upstream::default()
        };
        assert_eq!(offer_route(&direct), "OpenCode Zen");
    }

    #[test]
    fn recognizes_chained_jev_versions_without_classifying_jev_router_as_s1() {
        for id in [
            "jev",
            "jev-1.13-free",
            "typesafe/jev-latest",
            "red/red/openrouter/typesafe/jev-2.0",
            "TYPESAFE/JEV-1.13",
        ] {
            assert!(is_jev_evaluator(id), "expected JEV evaluator: {id}");
        }
        for id in [
            "typesafe/jev-router",
            "red/openrouter/typesafe/jev-router-v2",
            "red/openrouter/typesafe/jev-router.1",
            "gpt-6",
            "my-jev-model",
        ] {
            assert!(!is_jev_evaluator(id), "expected non-evaluator: {id}");
        }
    }

    #[test]
    fn reads_canonical_red_hops_alongside_older_red_router_prefixes() {
        assert_eq!(
            route("red/red/openrouter/typesafe/jev-1.13"),
            ParsedRoute {
                hops: vec!["red".into(), "red".into()],
                provider: Some("openrouter".into()),
                model: "typesafe/jev-1.13".into(),
            }
        );
        assert_eq!(
            route("red-router/red/openrouter/typesafe/jev-1.13"),
            ParsedRoute {
                hops: vec!["red-router".into(), "red".into()],
                provider: Some("openrouter".into()),
                model: "typesafe/jev-1.13".into(),
            }
        );
        assert_eq!(hop_name("red"), "RedRouter");
    }
}
