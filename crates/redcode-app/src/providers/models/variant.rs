//! 1:1 port of `packages/app/src/providers/models/variant.ts`.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentModelRef<'a> {
    pub provider_id: &'a str,
    pub model_id: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentVariantConfig<'a> {
    pub model: Option<AgentModelRef<'a>>,
    pub variant: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelVariantConfig<'a> {
    pub provider_id: &'a str,
    pub model_id: &'a str,
    pub has_variants: bool,
}

/// Distinguishes `undefined` (unset), `null` (explicit default), and `string` (explicit variant).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectedVariant<'a> {
    Unset,
    Default,
    Named(&'a str),
}

#[derive(Clone, Copy, Debug)]
pub struct VariantInput<'a> {
    pub variants: &'a [&'a str],
    pub selected: SelectedVariant<'a>,
    pub configured: Option<&'a str>,
    pub preferred: Option<&'a str>,
}

pub fn get_configured_agent_variant<'a>(
    agent: Option<&AgentVariantConfig<'a>>,
    model: Option<&ModelVariantConfig<'_>>,
) -> Option<&'a str> {
    let agent = agent?;
    let variant = agent.variant.filter(|v| !v.is_empty())?;
    let agent_model = agent.model.as_ref()?;
    let model = model?;
    if !model.has_variants {
        return None;
    }
    if agent_model.provider_id != model.provider_id || agent_model.model_id != model.model_id {
        return None;
    }
    Some(variant)
}

pub fn resolve_model_variant<'a>(input: VariantInput<'a>) -> Option<&'a str> {
    let selected = match input.selected {
        SelectedVariant::Default => return None,
        SelectedVariant::Named(v) => Some(v),
        SelectedVariant::Unset => None,
    };
    let value = selected.or(input.preferred).or(input.configured)?;
    if !value.is_empty() && value != "default" && input.variants.contains(&value) {
        Some(value)
    } else {
        None
    }
}

pub fn cycle_model_variant<'a>(input: VariantInput<'a>) -> Option<&'a str> {
    let current = resolve_model_variant(input);
    let next_index = match current {
        Some(c) => input.variants.iter().position(|&v| v == c)? + 1,
        None => 0,
    };
    input.variants.get(next_index).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const VARIANTS: [&str; 3] = ["low", "high", "xhigh"];

    #[test]
    fn configured_agent_variant_applies_only_when_model_matches() {
        let agent = AgentVariantConfig {
            model: Some(AgentModelRef {
                provider_id: "openai",
                model_id: "gpt-5.2",
            }),
            variant: Some("xhigh"),
        };
        assert_eq!(
            get_configured_agent_variant(
                Some(&agent),
                Some(&ModelVariantConfig {
                    provider_id: "openai",
                    model_id: "gpt-5.2",
                    has_variants: true,
                })
            ),
            Some("xhigh")
        );
        assert_eq!(
            get_configured_agent_variant(
                Some(&agent),
                Some(&ModelVariantConfig {
                    provider_id: "anthropic",
                    model_id: "claude-sonnet-4",
                    has_variants: true,
                })
            ),
            None
        );
    }

    #[test]
    fn resolve_prefers_selected_and_allows_explicit_default() {
        assert_eq!(
            resolve_model_variant(VariantInput {
                variants: &VARIANTS,
                selected: SelectedVariant::Named("high"),
                configured: Some("xhigh"),
                preferred: None,
            }),
            Some("high")
        );
        assert_eq!(
            resolve_model_variant(VariantInput {
                variants: &VARIANTS,
                selected: SelectedVariant::Default,
                configured: Some("xhigh"),
                preferred: None,
            }),
            None
        );
    }

    #[test]
    fn cycles_from_configured_last_and_explicit_default() {
        assert_eq!(
            cycle_model_variant(VariantInput {
                variants: &VARIANTS,
                selected: SelectedVariant::Unset,
                configured: Some("high"),
                preferred: None,
            }),
            Some("xhigh")
        );
        assert_eq!(
            cycle_model_variant(VariantInput {
                variants: &VARIANTS,
                selected: SelectedVariant::Unset,
                configured: Some("xhigh"),
                preferred: None,
            }),
            None
        );
        assert_eq!(
            cycle_model_variant(VariantInput {
                variants: &VARIANTS,
                selected: SelectedVariant::Default,
                configured: Some("xhigh"),
                preferred: None,
            }),
            Some("low")
        );
    }

    #[test]
    fn prefers_saved_variant_to_configuration_including_explicit_default() {
        let base = VariantInput {
            variants: &["low", "high"],
            selected: SelectedVariant::Unset,
            configured: Some("high"),
            preferred: None,
        };
        assert_eq!(
            resolve_model_variant(VariantInput {
                preferred: Some("low"),
                ..base
            }),
            Some("low")
        );
        assert_eq!(
            resolve_model_variant(VariantInput {
                preferred: Some("default"),
                ..base
            }),
            None
        );
        assert_eq!(
            resolve_model_variant(VariantInput {
                preferred: Some("low"),
                selected: SelectedVariant::Default,
                ..base
            }),
            None
        );
        assert_eq!(
            resolve_model_variant(VariantInput {
                preferred: Some("low"),
                selected: SelectedVariant::Named("high"),
                ..base
            }),
            Some("high")
        );
        assert_eq!(
            cycle_model_variant(VariantInput {
                preferred: Some("high"),
                ..base
            }),
            None
        );
        assert_eq!(
            cycle_model_variant(VariantInput {
                preferred: Some("default"),
                ..base
            }),
            Some("low")
        );
    }

    #[test]
    fn normalizes_unavailable_selections_instead_of_applying_another_variant() {
        assert_eq!(
            resolve_model_variant(VariantInput {
                variants: &["low"],
                selected: SelectedVariant::Named("high"),
                configured: Some("low"),
                preferred: None,
            }),
            None
        );
        assert_eq!(
            resolve_model_variant(VariantInput {
                variants: &["low"],
                selected: SelectedVariant::Unset,
                configured: Some("low"),
                preferred: Some("high"),
            }),
            None
        );
        assert_eq!(
            cycle_model_variant(VariantInput {
                variants: &[],
                selected: SelectedVariant::Unset,
                configured: None,
                preferred: None,
            }),
            None
        );
    }
}
