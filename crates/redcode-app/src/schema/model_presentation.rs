//! 1:1 port of `packages/schema/src/model-presentation.ts`.
//!
//! How clients put models into words and order them in pickers. Shared by the TUI and the desktop
//! app so both read and sort a catalog the same way.

use crate::schema::router::{self, Offer, OfferPrice, RoutedModel};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelUpstream {
    pub name: String,
    pub subscription: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelInfo {
    pub id: String,
    pub provider_id: String,
    pub name: String,
    pub via: Option<String>,
    pub flat: bool,
    pub aliases: Vec<String>,
    pub upstream: Option<ModelUpstream>,
    pub offers: Vec<Offer>,
}

impl RoutedModel for ModelInfo {
    fn id(&self) -> &str {
        &self.id
    }
    fn flat(&self) -> bool {
        self.flat
    }
    fn offers(&self) -> &[Offer] {
        &self.offers
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderRouterInfo {
    pub role: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderInfo {
    pub id: String,
    pub name: String,
    pub integration_id: Option<String>,
    pub router: Option<ProviderRouterInfo>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModelRef {
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(rename = "modelID")]
    pub model_id: String,
}

pub type AliasesFormatter = Box<dyn Fn(&str) -> String>;
pub type PriceFormatter = Box<dyn Fn(&OfferPrice) -> String>;

pub struct Text {
    pub aliases: AliasesFormatter,
    pub automatic_route: String,
    pub subscription: String,
    pub free: String,
    pub price: PriceFormatter,
    pub available: String,
    pub unavailable: String,
    pub serving_now: String,
    pub cannot_be_pinned: String,
}

impl Default for Text {
    fn default() -> Self {
        text()
    }
}

pub fn text() -> Text {
    Text {
        aliases: Box::new(|aliases| format!("aliases: {aliases}")),
        automatic_route: "automatic route".into(),
        subscription: "subscription".into(),
        free: "free".into(),
        price: Box::new(|price| format!("{}/{} per 1M", dollars(price.input), dollars(price.output))),
        available: "available".into(),
        unavailable: "unavailable".into(),
        serving_now: "serving now".into(),
        cannot_be_pinned: "cannot be pinned".into(),
    }
}

/// The connection and any reported hops, without changing the model ID sent to the provider.
pub fn model_route(model: &ModelInfo, provider: Option<&ProviderInfo>, separator: &str) -> String {
    let connection = provider.map_or(model.provider_id.as_str(), |p| p.name.as_str());
    if model.provider_id != "red-router" && model.provider_id != "9router" {
        return connection.to_owned();
    }
    let routed = router::route_of(model);
    let hops: Vec<String> = match model.via.as_deref().filter(|v| !v.is_empty()) {
        Some(via) => vec![via.to_owned()],
        None => routed.hops.iter().map(|h| router::hop_name(h)).collect(),
    };
    let upstream: Option<&str> = model
        .upstream
        .as_ref()
        .map(|u| u.name.as_str())
        .or_else(|| (!model.flat).then_some(routed.provider.as_deref()).flatten());

    let mut parts: Vec<&str> = Vec::new();
    if !connection.is_empty() {
        parts.push(connection);
    }
    for hop in &hops {
        if !hop.is_empty() {
            parts.push(hop.as_str());
        }
    }
    if let Some(up) = upstream.filter(|u| !u.is_empty()) {
        parts.push(up);
    }
    parts.join(separator)
}

/// What a RedRouter connection's key may do, in words (`admin key`).
pub fn key_role_label(provider: Option<&ProviderInfo>) -> Option<String> {
    let role = provider?.router.as_ref()?.role.as_deref()?;
    if role.is_empty() {
        None
    } else {
        Some(format!("{role} key"))
    }
}

/// The provider an integration connected that carries a RedRouter key role, if any.
pub fn integration_router_provider<'a>(
    providers: &'a [ProviderInfo],
    integration_id: &str,
) -> Option<&'a ProviderInfo> {
    providers.iter().find(|provider| {
        (provider.integration_id.as_deref() == Some(integration_id)
            || provider.id == integration_id)
            && provider
                .router
                .as_ref()
                .and_then(|r| r.role.as_deref())
                .is_some_and(|r| !r.is_empty())
    })
}

/// The key role of the provider an integration connected, for the integration's own rows.
pub fn integration_key_role(providers: &[ProviderInfo], integration_id: &str) -> Option<String> {
    key_role_label(integration_router_provider(providers, integration_id))
}

/// The details a picker row shows under a model: route, id, aliases, and whether it routes itself
/// or bills a subscription.
pub fn model_details(
    model: &ModelInfo,
    provider: Option<&ProviderInfo>,
    words: Option<&Text>,
) -> Vec<String> {
    let default_words;
    let words = match words {
        Some(w) => w,
        None => {
            default_words = text();
            &default_words
        }
    };
    let mut parts = vec![
        model_route(model, provider, router::HOP_SEPARATOR),
        model.id.clone(),
    ];
    if !model.aliases.is_empty() {
        parts.push((words.aliases)(&model.aliases.join(", ")));
    }
    if model.flat {
        parts.push(words.automatic_route.clone());
    }
    if model.upstream.as_ref().is_some_and(|u| u.subscription) {
        parts.push(words.subscription.clone());
    }
    parts
}

pub fn model_description(
    model: &ModelInfo,
    provider: Option<&ProviderInfo>,
    words: Option<&Text>,
) -> String {
    model_details(model, provider, words).join(" · ")
}

/// How an offer of a flat model reads in a picker: price, availability, and whether it serves now
/// or can be pinned.
pub fn offer_details(
    offer: &Offer,
    lead: bool,
    has_pinned_model: bool,
    words: Option<&Text>,
) -> String {
    let default_words;
    let words = match words {
        Some(w) => w,
        None => {
            default_words = text();
            &default_words
        }
    };
    let mut parts = Vec::new();
    if let Some(price) = offer_price(offer, Some(words))
        && !price.is_empty()
    {
        parts.push(price);
    }
    let avail = if offer.available {
        &words.available
    } else {
        &words.unavailable
    };
    if !avail.is_empty() {
        parts.push(avail.clone());
    }
    if lead && !words.serving_now.is_empty() {
        parts.push(words.serving_now.clone());
    }
    if !has_pinned_model && !words.cannot_be_pinned.is_empty() {
        parts.push(words.cannot_be_pinned.clone());
    }
    parts.join(" · ")
}

/// An offer's price in dollars per million tokens (`$3/$15 per 1M`), `free`, or `None` when unknown.
pub fn offer_price(offer: &Offer, words: Option<&Text>) -> Option<String> {
    let default_words;
    let words = match words {
        Some(w) => w,
        None => {
            default_words = text();
            &default_words
        }
    };
    if offer.free {
        return Some(words.free.clone());
    }
    let price = offer.price.as_ref()?;
    Some((words.price)(price))
}

/// A price in dollars rounded to four decimals, or `?` when unknown.
pub fn dollars(value: Option<f64>) -> String {
    let Some(value) = value else {
        return "?".to_owned();
    };
    let scaled = (value * 10_000.0).round() / 10_000.0;
    let formatted = format!("{scaled:.4}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    let normalized = if trimmed == "-0" { "0" } else { trimmed };
    format!("${normalized}")
}

pub fn model_label(model: &ModelInfo, providers: &[ProviderInfo]) -> String {
    let provider = providers.iter().find(|p| p.id == model.provider_id);
    format!(
        "{} · {} ({})",
        model_route(model, provider, router::HOP_SEPARATOR),
        model.name,
        model.id
    )
}

#[derive(Clone, Debug)]
pub struct CatalogUpdate {
    pub name: String,
    pub added: usize,
    pub removed: usize,
    pub renamed: usize,
}

/// Announces a background router catalog refresh, e.g. `RedRouter catalog updated: +2/−1 models, 3 renamed`.
pub fn catalog_update_message(update: &CatalogUpdate) -> Option<String> {
    if update.added == 0 && update.removed == 0 && update.renamed == 0 {
        return None;
    }
    let renamed = if update.renamed > 0 {
        format!(", {} renamed", update.renamed)
    } else {
        String::new()
    };
    Some(format!(
        "{} catalog updated: +{}/\u{2212}{} models{renamed}",
        update.name, update.added, update.removed
    ))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CacheCostTier {
    pub read: f64,
    pub write: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CostTier {
    pub input: f64,
    pub output: Option<f64>,
    pub cache: Option<CacheCostTier>,
}

#[derive(Clone, Debug, Default)]
pub struct PricingModel {
    pub cost: Vec<CostTier>,
    pub catalog_rates: Option<Vec<f64>>,
}

/// Free requires known zero input/output prices, including every tier and declared cache charge.
pub fn free(model: &PricingModel) -> bool {
    if model.cost.is_empty() {
        return false;
    }
    if let Some(rates) = model.catalog_rates.as_ref()
        && !rates.iter().all(|&p| p == 0.0)
    {
        return false;
    }
    model.cost.iter().all(|cost| {
        cost.input == 0.0
            && cost.output == Some(0.0)
            && cost
                .cache
                .is_none_or(|c| c.read == 0.0 && c.write == 0.0)
    })
}

pub fn preference_key(model: &ModelRef) -> String {
    format!("{}/{}", model.provider_id, model.model_id)
}

/// The recent list after choosing `model`: newest first, unique, at most ten.
pub fn recent_models(model: &ModelRef, recent: &[ModelRef]) -> Vec<ModelRef> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in std::iter::once(model).chain(recent.iter()) {
        let key = preference_key(item);
        if seen.insert(key) {
            out.push(item.clone());
            if out.len() == 10 {
                break;
            }
        }
    }
    out
}

/// The favorites after (un)marking `model`: a new favorite goes first, the others keep their order.
pub fn favorite_models(model: &ModelRef, favorite: &[ModelRef], enabled: bool) -> Vec<ModelRef> {
    let target = preference_key(model);
    let mut current: Vec<ModelRef> = favorite
        .iter()
        .filter(|item| preference_key(item) != target)
        .cloned()
        .collect();
    if enabled {
        current.insert(0, model.clone());
    }
    current
}

/// The next entry of `list` from `current` in `direction` (`1` or `-1`), wrapping around.
pub fn cycle_model<'a>(
    list: &'a [ModelRef],
    current: Option<&ModelRef>,
    direction: i8,
) -> Option<&'a ModelRef> {
    if list.is_empty() {
        return None;
    }
    let idx = current.and_then(|cur| {
        let key = preference_key(cur);
        list.iter().position(|item| preference_key(item) == key)
    });
    match idx {
        None => Some(&list[if direction >= 0 { 0 } else { list.len() - 1 }]),
        Some(i) => {
            let next = if direction >= 0 {
                (i + 1) % list.len()
            } else {
                (i + list.len() - 1) % list.len()
            };
            Some(&list[next])
        }
    }
}

pub trait HasModelValue {
    fn value(&self) -> &ModelRef;
}

/// Search results with favorites first, keeping the match order within each half.
pub fn prioritize_favorites<T: HasModelValue + Clone>(
    options: &[T],
    favorites: &HashSet<String>,
) -> Vec<T> {
    let mut out = options.to_vec();
    out.sort_by(|a, b| {
        let a_fav = u8::from(favorites.contains(&preference_key(a.value())));
        let b_fav = u8::from(favorites.contains(&preference_key(b.value())));
        b_fav.cmp(&a_fav)
    });
    out
}

pub trait SortableModelOption {
    fn provider_id(&self) -> Option<&str> {
        None
    }
    fn provider_name(&self) -> Option<&str> {
        None
    }
    fn release_date(&self) -> f64;
    fn title(&self) -> &str;
    fn footer(&self) -> Option<&str> {
        None
    }
}

fn locale_cmp(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

/// Picker order: grouped lists put OpenCode Go, then OpenCode Zen, then providers by name; within
/// a group (and in ungrouped search results) free models first, then newest first, then by title.
pub fn sort_model_options<T: SortableModelOption + Clone>(options: &[T], grouped: bool) -> Vec<T> {
    let mut out = options.to_vec();
    out.sort_by(|a, b| {
        if grouped {
            let go_cmp = u8::from(b.provider_id() == Some("opencode-go"))
                .cmp(&u8::from(a.provider_id() == Some("opencode-go")));
            if go_cmp != Ordering::Equal {
                return go_cmp;
            }
            let zen_cmp = u8::from(b.provider_id() == Some("opencode"))
                .cmp(&u8::from(a.provider_id() == Some("opencode")));
            if zen_cmp != Ordering::Equal {
                return zen_cmp;
            }
            let name_cmp = locale_cmp(
                a.provider_name().unwrap_or(""),
                b.provider_name().unwrap_or(""),
            );
            if name_cmp != Ordering::Equal {
                return name_cmp;
            }
        }
        let free_cmp = u8::from(b.footer() == Some("Free"))
            .cmp(&u8::from(a.footer() == Some("Free")));
        if free_cmp != Ordering::Equal {
            return free_cmp;
        }
        let release_cmp = b
            .release_date()
            .partial_cmp(&a.release_date())
            .unwrap_or(Ordering::Equal);
        if release_cmp != Ordering::Equal {
            return release_cmp;
        }
        locale_cmp(a.title(), b.title())
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::router::Upstream;

    #[test]
    fn catalog_update_message_counts_added_removed_renamed_and_stays_quiet_when_zero() {
        assert_eq!(
            catalog_update_message(&CatalogUpdate {
                name: "RedRouter".into(),
                added: 2,
                removed: 1,
                renamed: 0,
            })
            .as_deref(),
            Some("RedRouter catalog updated: +2/−1 models")
        );
        assert_eq!(
            catalog_update_message(&CatalogUpdate {
                name: "RedRouter".into(),
                added: 0,
                removed: 0,
                renamed: 3,
            })
            .as_deref(),
            Some("RedRouter catalog updated: +0/−0 models, 3 renamed")
        );
        assert_eq!(
            catalog_update_message(&CatalogUpdate {
                name: "RedRouter".into(),
                added: 0,
                removed: 0,
                renamed: 0,
            }),
            None
        );
    }

    #[test]
    fn offer_details_and_price_formatting_match_ts_tests() {
        let offer = Offer {
            id: "zen/jev-1.13".into(),
            pin_id: None,
            provider: Upstream {
                id: "zen".into(),
                name: "OpenCode Zen".into(),
                ..Upstream::default()
            },
            via: Vec::new(),
            available: true,
            price: Some(OfferPrice {
                input: Some(0.3),
                output: Some(1.25),
            }),
            free: false,
        };
        assert_eq!(
            offer_details(&offer, true, true, None),
            "$0.3/$1.25 per 1M · available · serving now"
        );
        let unavailable = Offer {
            available: false,
            price: None,
            ..offer.clone()
        };
        assert_eq!(
            offer_details(&unavailable, false, false, None),
            "unavailable · cannot be pinned"
        );
        let free_offer = Offer {
            free: true,
            ..offer.clone()
        };
        assert_eq!(offer_price(&free_offer, None).as_deref(), Some("free"));
        let half_unknown = Offer {
            free: false,
            price: Some(OfferPrice {
                input: None,
                output: Some(15.0),
            }),
            ..offer.clone()
        };
        assert_eq!(
            offer_price(&half_unknown, None).as_deref(),
            Some("?/$15 per 1M")
        );

        let mut custom = text();
        custom.available = "disponível".into();
        custom.price = Box::new(|p| format!("{}|{}", p.input.unwrap(), p.output.unwrap()));
        assert_eq!(
            offer_details(&offer, false, true, Some(&custom)),
            "0.3|1.25 · disponível"
        );
    }

    #[test]
    fn model_description_handles_direct_and_routed_flat_subscriptions() {
        let direct = ModelInfo {
            id: "claude".into(),
            provider_id: "anthropic".into(),
            name: "Claude".into(),
            ..ModelInfo::default()
        };
        let anthropic = ProviderInfo {
            id: "anthropic".into(),
            name: "Anthropic".into(),
            ..ProviderInfo::default()
        };
        assert_eq!(
            model_description(&direct, Some(&anthropic), None),
            "Anthropic · claude"
        );

        let routed = ModelInfo {
            id: "anthropic/claude".into(),
            provider_id: "red-router".into(),
            name: "Claude".into(),
            flat: true,
            aliases: vec!["sonnet".into()],
            upstream: Some(ModelUpstream {
                name: "Antigravity".into(),
                subscription: true,
            }),
            ..ModelInfo::default()
        };
        let router_provider = ProviderInfo {
            id: "red-router".into(),
            name: "RedRouter".into(),
            ..ProviderInfo::default()
        };
        assert_eq!(
            model_description(&routed, Some(&router_provider), None),
            "RedRouter » Antigravity · anthropic/claude · aliases: sonnet · automatic route · subscription"
        );
    }

    #[test]
    fn prioritize_favorites_keeps_relative_order_in_both_halves() {
        #[derive(Clone)]
        struct Item {
            title: &'static str,
            value: ModelRef,
        }
        impl HasModelValue for Item {
            fn value(&self) -> &ModelRef {
                &self.value
            }
        }
        let items = vec![
            Item {
                title: "Best match",
                value: ModelRef {
                    provider_id: "test".into(),
                    model_id: "best".into(),
                },
            },
            Item {
                title: "Favorite match",
                value: ModelRef {
                    provider_id: "test".into(),
                    model_id: "favorite".into(),
                },
            },
            Item {
                title: "Second best match",
                value: ModelRef {
                    provider_id: "test".into(),
                    model_id: "second-best".into(),
                },
            },
            Item {
                title: "Second favorite match",
                value: ModelRef {
                    provider_id: "test".into(),
                    model_id: "second-favorite".into(),
                },
            },
        ];
        let favs: HashSet<String> = ["test/favorite".into(), "test/second-favorite".into()]
            .into_iter()
            .collect();
        let titles: Vec<&str> = prioritize_favorites(&items, &favs)
            .into_iter()
            .map(|i| i.title)
            .collect();
        assert_eq!(
            titles,
            vec![
                "Favorite match",
                "Second favorite match",
                "Best match",
                "Second best match"
            ]
        );
    }

    #[test]
    fn sort_model_options_matches_all_five_ts_cases() {
        #[derive(Clone)]
        struct Opt {
            provider_id: Option<&'static str>,
            provider_name: Option<&'static str>,
            release_date: f64,
            title: &'static str,
            footer: Option<&'static str>,
        }
        impl SortableModelOption for Opt {
            fn provider_id(&self) -> Option<&str> {
                self.provider_id
            }
            fn provider_name(&self) -> Option<&str> {
                self.provider_name
            }
            fn release_date(&self) -> f64 {
                self.release_date
            }
            fn title(&self) -> &str {
                self.title
            }
            fn footer(&self) -> Option<&str> {
                self.footer
            }
        }

        for mode in ["browse", "search", "provider"] {
            let options = vec![
                Opt {
                    provider_id: Some(if mode == "provider" {
                        "anthropic"
                    } else {
                        "opencode"
                    }),
                    provider_name: None,
                    release_date: 1.0,
                    title: "Claude Haiku 3",
                    footer: None,
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: None,
                    release_date: 2.0,
                    title: "Claude Haiku 4.5",
                    footer: None,
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: None,
                    release_date: 0.0,
                    title: "Claude Haiku Free",
                    footer: Some("Free"),
                },
            ];
            let titles: Vec<&str> = sort_model_options(&options, mode == "provider")
                .into_iter()
                .map(|o| o.title)
                .collect();
            assert_eq!(
                titles,
                vec!["Claude Haiku Free", "Claude Haiku 4.5", "Claude Haiku 3"]
            );
        }

        let grouped_go_zen = sort_model_options(
            &[
                Opt {
                    provider_id: Some("openai"),
                    provider_name: Some("OpenAI"),
                    release_date: 3.0,
                    title: "GPT 5",
                    footer: None,
                },
                Opt {
                    provider_id: Some("opencode"),
                    provider_name: Some("OpenCode Zen"),
                    release_date: 1.0,
                    title: "Claude Sonnet 4",
                    footer: None,
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: Some("Anthropic"),
                    release_date: 2.0,
                    title: "Claude Opus 4",
                    footer: None,
                },
                Opt {
                    provider_id: Some("opencode-go"),
                    provider_name: Some("OpenCode Go"),
                    release_date: 0.0,
                    title: "Kimi K3",
                    footer: None,
                },
            ],
            true,
        );
        let titles: Vec<&str> = grouped_go_zen.iter().map(|o| o.title).collect();
        assert_eq!(
            titles,
            vec!["Kimi K3", "Claude Sonnet 4", "Claude Opus 4", "GPT 5"]
        );

        let ungrouped = sort_model_options(
            &[
                Opt {
                    provider_id: Some("opencode-go"),
                    provider_name: None,
                    release_date: 3.0,
                    title: "Go model",
                    footer: None,
                },
                Opt {
                    provider_id: Some("opencode"),
                    provider_name: None,
                    release_date: 1.0,
                    title: "Free Zen model",
                    footer: Some("Free"),
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: None,
                    release_date: 4.0,
                    title: "Anthropic model",
                    footer: None,
                },
            ],
            false,
        );
        let ungrouped_titles: Vec<&str> = ungrouped.iter().map(|o| o.title).collect();
        assert_eq!(
            ungrouped_titles,
            vec!["Free Zen model", "Anthropic model", "Go model"]
        );

        let by_provider = sort_model_options(
            &[
                Opt {
                    provider_id: Some("google"),
                    provider_name: Some("Google"),
                    release_date: 5.0,
                    title: "Gemini 2.5 Pro",
                    footer: None,
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: Some("Anthropic"),
                    release_date: 4.0,
                    title: "Claude Sonnet 4",
                    footer: None,
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: Some("Anthropic"),
                    release_date: 6.0,
                    title: "Claude Opus 4",
                    footer: None,
                },
                Opt {
                    provider_id: Some("openai"),
                    provider_name: Some("OpenAI"),
                    release_date: 7.0,
                    title: "GPT 5",
                    footer: None,
                },
            ],
            true,
        );
        let by_provider_titles: Vec<&str> = by_provider.iter().map(|o| o.title).collect();
        assert_eq!(
            by_provider_titles,
            vec!["Claude Opus 4", "Claude Sonnet 4", "Gemini 2.5 Pro", "GPT 5"]
        );

        let same_date = sort_model_options(
            &[
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: Some("Anthropic"),
                    release_date: 5.0,
                    title: "Claude Sonnet 4",
                    footer: None,
                },
                Opt {
                    provider_id: Some("anthropic"),
                    provider_name: Some("Anthropic"),
                    release_date: 5.0,
                    title: "Claude Opus 4",
                    footer: None,
                },
            ],
            true,
        );
        let same_date_titles: Vec<&str> = same_date.iter().map(|o| o.title).collect();
        assert_eq!(same_date_titles, vec!["Claude Opus 4", "Claude Sonnet 4"]);
    }

    #[test]
    fn preferences_recents_favorites_cycling_and_free_pricing_match_ts() {
        let recent: Vec<ModelRef> = (0..12)
            .map(|i| ModelRef {
                provider_id: "provider".into(),
                model_id: format!("model-{i}"),
            })
            .collect();
        let chosen = ModelRef {
            provider_id: "provider".into(),
            model_id: "model-5".into(),
        };
        let mut expected = vec![chosen.clone()];
        expected.extend_from_slice(&recent[0..5]);
        expected.extend_from_slice(&recent[6..10]);
        assert_eq!(recent_models(&chosen, &recent), expected);

        let one = ModelRef {
            provider_id: "a".into(),
            model_id: "one".into(),
        };
        let two = ModelRef {
            provider_id: "a".into(),
            model_id: "two".into(),
        };
        let three = ModelRef {
            provider_id: "a".into(),
            model_id: "three".into(),
        };
        assert_eq!(
            favorite_models(&two, &[one.clone(), two.clone()], true),
            vec![two.clone(), one.clone()]
        );
        assert_eq!(
            favorite_models(&one, &[one.clone(), two.clone()], false),
            vec![two.clone()]
        );

        let list = [one.clone(), two.clone(), three.clone()];
        assert_eq!(cycle_model(&list, Some(&list[2]), 1), Some(&list[0]));
        assert_eq!(cycle_model(&list, Some(&list[0]), -1), Some(&list[2]));
        assert_eq!(
            cycle_model(
                &list,
                Some(&ModelRef {
                    provider_id: "b".into(),
                    model_id: "x".into()
                }),
                1
            ),
            Some(&list[0])
        );
        assert_eq!(cycle_model(&list, None, -1), Some(&list[2]));
        assert_eq!(cycle_model(&[], Some(&list[0]), 1), None);

        assert!(!free(&PricingModel {
            cost: vec![],
            catalog_rates: None,
        }));
        assert!(!free(&PricingModel {
            cost: vec![CostTier {
                input: 0.0,
                output: None,
                cache: None,
            }],
            catalog_rates: None,
        }));
        assert!(free(&PricingModel {
            cost: vec![CostTier {
                input: 0.0,
                output: Some(0.0),
                cache: None,
            }],
            catalog_rates: None,
        }));
        assert!(!free(&PricingModel {
            cost: vec![CostTier {
                input: 0.0,
                output: Some(1.0),
                cache: None,
            }],
            catalog_rates: None,
        }));
        assert!(!free(&PricingModel {
            cost: vec![CostTier {
                input: 0.0,
                output: Some(0.0),
                cache: Some(CacheCostTier {
                    read: 0.0,
                    write: 1.0,
                }),
            }],
            catalog_rates: None,
        }));
        assert!(!free(&PricingModel {
            cost: vec![
                CostTier {
                    input: 0.0,
                    output: Some(0.0),
                    cache: None,
                },
                CostTier {
                    input: 1.0,
                    output: Some(0.0),
                    cache: None,
                },
            ],
            catalog_rates: None,
        }));
        assert!(!free(&PricingModel {
            cost: vec![CostTier {
                input: 0.0,
                output: Some(0.0),
                cache: None,
            }],
            catalog_rates: Some(vec![10.0]),
        }));
    }
}
