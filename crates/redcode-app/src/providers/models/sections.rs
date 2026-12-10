//! 1:1 port of `packages/app/src/providers/models/sections.ts`.

use crate::providers::catalog::connect_order::fuzzy_subsequence_match;
use crate::providers::models::search::matches_model_search;
use crate::schema::model_presentation::{
    HasModelValue, ModelRef, SortableModelOption, preference_key, prioritize_favorites,
    sort_model_options,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelOptionBase {
    pub key: String,
    pub value: ModelRef,
    pub title: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    pub provider_name: String,
    /// The connection and router hops, the section a model is listed under.
    pub category: String,
    pub description: String,
    pub release_date: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<String>,
}

impl HasModelValue for ModelOptionBase {
    fn value(&self) -> &ModelRef {
        &self.value
    }
}

impl SortableModelOption for ModelOptionBase {
    fn provider_id(&self) -> Option<&str> {
        Some(&self.provider_id)
    }

    fn provider_name(&self) -> Option<&str> {
        Some(&self.provider_name)
    }

    fn release_date(&self) -> f64 {
        self.release_date
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn footer(&self) -> Option<&str> {
        self.footer.as_deref()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelSectionKind {
    Results,
    Favorites,
    Recent,
    Route,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelSection<T> {
    pub key: String,
    pub kind: ModelSectionKind,
    /// The route a `Route` section lists.
    pub category: Option<String>,
    pub items: Vec<T>,
}

pub struct ModelSectionsInput<'a> {
    pub search: &'a str,
    pub favorites: &'a [ModelRef],
    pub recent: &'a [ModelRef],
    pub provider: Option<&'a str>,
}

/// The picker's sections, as the TUI's model dialog builds them.
pub fn model_sections(
    options: &[ModelOptionBase],
    input: ModelSectionsInput<'_>,
) -> Vec<ModelSection<ModelOptionBase>> {
    let needle = input.search.trim();

    if !needle.is_empty() {
        let exact: Vec<ModelOptionBase> = options
            .iter()
            .filter(|option| {
                matches_model_search(
                    needle,
                    &[
                        &option.title,
                        &option.value.model_id,
                        &option.provider_name,
                        &option.description,
                    ],
                )
            })
            .cloned()
            .collect();

        let found: Vec<ModelOptionBase> = if !exact.is_empty() {
            exact
        } else {
            options
                .iter()
                .filter(|option| {
                    fuzzy_subsequence_match(needle, &option.title)
                        || fuzzy_subsequence_match(needle, &option.category)
                        || fuzzy_subsequence_match(needle, &option.description)
                })
                .cloned()
                .collect()
        };

        let fav_keys: HashSet<String> = input.favorites.iter().map(preference_key).collect();
        let sorted = sort_model_options(&found, false);
        let items = prioritize_favorites(&sorted, &fav_keys);

        return vec![ModelSection {
            key: "results".to_string(),
            kind: ModelSectionKind::Results,
            category: None,
            items,
        }];
    }

    let by_key: HashMap<String, &ModelOptionBase> = options
        .iter()
        .map(|opt| (preference_key(&opt.value), opt))
        .collect();
    let pick = |refs: &[ModelRef]| -> Vec<ModelOptionBase> {
        refs.iter()
            .filter_map(|r| by_key.get(&preference_key(r)).copied().cloned())
            .collect()
    };

    let favorites: Vec<ModelOptionBase> = if input.provider.is_some() {
        Vec::new()
    } else {
        pick(input.favorites)
    };
    let fav_option_keys: HashSet<String> = favorites.iter().map(|o| o.key.clone()).collect();
    let recent: Vec<ModelOptionBase> = if input.provider.is_some() {
        Vec::new()
    } else {
        pick(input.recent)
            .into_iter()
            .filter(|opt| !fav_option_keys.contains(&opt.key))
            .collect()
    };

    let mut listed: HashSet<String> = fav_option_keys;
    listed.extend(recent.iter().map(|o| o.key.clone()));

    let remaining: Vec<ModelOptionBase> = options
        .iter()
        .filter(|opt| !listed.contains(&opt.key))
        .cloned()
        .collect();
    let sorted_remaining = sort_model_options(&remaining, true);

    let mut route_order: Vec<String> = Vec::new();
    let mut routes: HashMap<String, Vec<ModelOptionBase>> = HashMap::new();
    for opt in sorted_remaining {
        if !routes.contains_key(&opt.category) {
            route_order.push(opt.category.clone());
        }
        routes.entry(opt.category.clone()).or_default().push(opt);
    }

    let mut sections = Vec::new();
    if !favorites.is_empty() {
        sections.push(ModelSection {
            key: "favorites".to_string(),
            kind: ModelSectionKind::Favorites,
            category: None,
            items: favorites,
        });
    }
    if !recent.is_empty() {
        sections.push(ModelSection {
            key: "recent".to_string(),
            kind: ModelSectionKind::Recent,
            category: None,
            items: recent,
        });
    }
    for category in route_order {
        if let Some(items) = routes.remove(&category) {
            sections.push(ModelSection {
                key: format!("route:{category}"),
                kind: ModelSectionKind::Route,
                category: Some(category),
                items,
            });
        }
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mref(provider_id: &str, model_id: &str) -> ModelRef {
        ModelRef {
            provider_id: provider_id.into(),
            model_id: model_id.into(),
        }
    }

    fn option(
        provider_id: &str,
        model_id: &str,
        title: Option<&str>,
        provider_name: Option<&str>,
        category: Option<&str>,
        release_date: f64,
        footer: Option<&str>,
    ) -> ModelOptionBase {
        ModelOptionBase {
            key: format!("{provider_id}:{model_id}"),
            value: mref(provider_id, model_id),
            title: title.unwrap_or(model_id).into(),
            provider_id: provider_id.into(),
            provider_name: provider_name.unwrap_or(provider_id).into(),
            category: category.unwrap_or(provider_id).into(),
            description: format!("{provider_id} · {model_id}"),
            release_date,
            footer: footer.map(str::to_string),
        }
    }

    fn catalog() -> Vec<ModelOptionBase> {
        vec![
            option(
                "anthropic",
                "claude-sonnet",
                Some("Claude Sonnet"),
                Some("Anthropic"),
                Some("Anthropic"),
                2.0,
                None,
            ),
            option(
                "anthropic",
                "claude-opus",
                Some("Claude Opus"),
                Some("Anthropic"),
                Some("Anthropic"),
                3.0,
                None,
            ),
            option(
                "red-router",
                "anthropic/claude-sonnet",
                Some("Claude Sonnet"),
                Some("RedRouter"),
                Some("RedRouter » Antigravity"),
                2.0,
                None,
            ),
            option(
                "opencode",
                "big-pickle",
                Some("Big Pickle"),
                Some("OpenCode Zen"),
                Some("OpenCode Zen"),
                0.0,
                Some("Free"),
            ),
        ]
    }

    fn keys(sections: &[ModelSection<ModelOptionBase>]) -> Vec<(String, Vec<String>)> {
        sections
            .iter()
            .map(|s| (s.key.clone(), s.items.iter().map(|i| i.key.clone()).collect()))
            .collect()
    }

    #[test]
    fn lists_favorites_then_recent_without_favorites_then_every_other_model_by_route() {
        let opts = catalog();
        let sections = model_sections(
            &opts,
            ModelSectionsInput {
                search: "",
                favorites: &[mref("anthropic", "claude-opus")],
                recent: &[
                    mref("anthropic", "claude-opus"),
                    mref("red-router", "anthropic/claude-sonnet"),
                    mref("gone", "removed"),
                ],
                provider: None,
            },
        );
        assert_eq!(
            keys(&sections),
            vec![
                ("favorites".into(), vec!["anthropic:claude-opus".into()]),
                (
                    "recent".into(),
                    vec!["red-router:anthropic/claude-sonnet".into()]
                ),
                (
                    "route:OpenCode Zen".into(),
                    vec!["opencode:big-pickle".into()]
                ),
                (
                    "route:Anthropic".into(),
                    vec!["anthropic:claude-sonnet".into()]
                ),
            ]
        );
    }

    #[test]
    fn skips_favorites_and_recent_in_a_picker_for_one_provider() {
        let opts: Vec<_> = catalog()
            .into_iter()
            .filter(|o| o.provider_id == "anthropic")
            .collect();
        let sections = model_sections(
            &opts,
            ModelSectionsInput {
                search: "",
                favorites: &[mref("anthropic", "claude-opus")],
                recent: &[mref("anthropic", "claude-sonnet")],
                provider: Some("anthropic"),
            },
        );
        assert_eq!(
            keys(&sections),
            vec![(
                "route:Anthropic".into(),
                vec![
                    "anthropic:claude-opus".into(),
                    "anthropic:claude-sonnet".into(),
                ]
            )]
        );
    }

    #[test]
    fn puts_favorites_first_among_search_results() {
        let opts = catalog();
        let sections = model_sections(
            &opts,
            ModelSectionsInput {
                search: "sonnet",
                favorites: &[mref("red-router", "anthropic/claude-sonnet")],
                recent: &[],
                provider: None,
            },
        );
        assert_eq!(
            keys(&sections),
            vec![(
                "results".into(),
                vec![
                    "red-router:anthropic/claude-sonnet".into(),
                    "anthropic:claude-sonnet".into(),
                ]
            )]
        );
    }

    #[test]
    fn searches_routes_and_ids_and_falls_back_to_fuzzy_matching() {
        let opts = catalog();
        assert_eq!(
            keys(&model_sections(
                &opts,
                ModelSectionsInput {
                    search: "antigravity",
                    favorites: &[],
                    recent: &[],
                    provider: None,
                }
            )),
            vec![(
                "results".into(),
                vec!["red-router:anthropic/claude-sonnet".into()]
            )]
        );
        assert_eq!(
            keys(&model_sections(
                &opts,
                ModelSectionsInput {
                    search: "bgpkl",
                    favorites: &[],
                    recent: &[],
                    provider: None,
                }
            )),
            vec![("results".into(), vec!["opencode:big-pickle".into()])]
        );
        assert_eq!(
            keys(&model_sections(
                &opts,
                ModelSectionsInput {
                    search: "no-matching-model",
                    favorites: &[],
                    recent: &[],
                    provider: None,
                }
            )),
            vec![("results".into(), vec![])]
        );
    }

    #[test]
    fn a_whole_query_names_one_model_even_when_its_words_appear_in_others() {
        let similar = vec![
            option("opencode", "mobile-a", Some("Mobile Model A"), None, None, 0.0, None),
            option("opencode", "mobile-b", Some("Mobile Model B"), None, None, 0.0, None),
        ];
        assert_eq!(
            keys(&model_sections(
                &similar,
                ModelSectionsInput {
                    search: "Mobile Model B",
                    favorites: &[],
                    recent: &[],
                    provider: None,
                }
            )),
            vec![("results".into(), vec!["opencode:mobile-b".into()])]
        );
    }
}
