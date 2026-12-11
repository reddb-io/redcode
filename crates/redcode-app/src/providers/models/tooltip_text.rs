//! 1:1 port of `packages/app/src/providers/models/tooltip-text.ts`.

use crate::providers::models::models::ListedModel;
use crate::runtime::react::language::SharedLanguage;

fn group_thousands(digits: &str) -> String {
    let bytes = digits.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + len / 3);
    for (idx, &byte) in bytes.iter().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(byte as char);
    }
    out
}

/// English (`en`) number formatting matching `Number.prototype.toLocaleString("en")`.
fn format_locale_number(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }
    let normalized = if value == 0.0 { 0.0 } else { value };
    let negative = normalized.is_sign_negative();
    let abs = normalized.abs();

    let formatted = if abs.fract() == 0.0 && abs <= (u128::MAX as f64) {
        format!("{abs:.0}")
    } else {
        let rounded = format!("{abs:.3}");
        rounded
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };

    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (formatted.as_str(), None),
    };

    let grouped = group_thousands(int_part);
    let mut out = String::new();
    if negative && (grouped != "0" || frac_part.is_some()) {
        out.push('-');
    }
    out.push_str(&grouped);
    if let Some(frac) = frac_part {
        out.push('.');
        out.push_str(frac);
    }
    out
}

/// Builds the multi-line tooltip description for a listed model (`modelTooltipDescription`).
pub fn model_tooltip_description(
    model: &ListedModel,
    language: &SharedLanguage,
    free: bool,
) -> String {
    let input_caps = &model.model.capabilities.input;
    let inputs = [
        (input_caps.text, "model.input.text"),
        (input_caps.audio, "model.input.audio"),
        (input_caps.image, "model.input.image"),
        (input_caps.video, "model.input.video"),
        (input_caps.pdf, "model.input.pdf"),
    ]
    .into_iter()
    .filter(|&(enabled, _)| enabled)
    .map(|(_, key)| language.t(key, None))
    .collect::<Vec<_>>()
    .join(", ");

    let mut tags = Vec::new();
    if model.latest {
        let tag = language.t("model.tag.latest", None);
        if !tag.is_empty() {
            tags.push(tag);
        }
    }
    if free {
        let tag = language.t("model.tag.free", None);
        if !tag.is_empty() {
            tags.push(tag);
        }
    }

    let tag_suffix = if tags.is_empty() {
        String::new()
    } else {
        format!(" ({})", tags.join(", "))
    };

    let mut lines = Vec::with_capacity(5);
    lines.push(format!(
        "{}: {}{}",
        language.t("model.tooltip.model", None),
        model.name,
        tag_suffix
    ));
    lines.push(format!(
        "{}: {}",
        language.t("model.tooltip.provider", None),
        model.provider.name
    ));
    if !inputs.is_empty() {
        lines.push(format!(
            "{}: {}",
            language.t("model.tooltip.inputs", None),
            inputs
        ));
    }
    let reasoning_key = if model.model.capabilities.reasoning {
        "model.tooltip.reasoning.allowed"
    } else {
        "model.tooltip.reasoning.none"
    };
    lines.push(format!(
        "{}: {}",
        language.t("model.tooltip.reasoning", None),
        language.t(reasoning_key, None)
    ));
    lines.push(format!(
        "{}: {}",
        language.t("model.tooltip.context.label", None),
        format_locale_number(model.model.limit.context)
    ));

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::i18n::language::LanguageContext;
    use crate::runtime::react::language::shared_language;
    use crate::runtime::server::types::{
        Model, ModelCapabilities, ModelLimit, ModelModalities, Provider,
    };

    fn test_language() -> SharedLanguage {
        let lang = LanguageContext::default();
        lang.insert_messages([
            ("model.input.text", "Text"),
            ("model.input.image", "Image"),
            ("model.input.audio", "Audio"),
            ("model.input.video", "Video"),
            ("model.input.pdf", "PDF"),
            ("model.tag.latest", "Latest"),
            ("model.tag.free", "Free"),
            ("model.tooltip.model", "Model"),
            ("model.tooltip.provider", "Provider"),
            ("model.tooltip.inputs", "Inputs"),
            ("model.tooltip.reasoning", "Reasoning"),
            ("model.tooltip.reasoning.allowed", "Supported"),
            ("model.tooltip.reasoning.none", "None"),
            ("model.tooltip.context.label", "Context"),
        ]);
        shared_language(&lang)
    }

    fn sample_model(
        name: &str,
        provider_name: &str,
        latest: bool,
        reasoning: bool,
        context: f64,
        input: ModelModalities,
    ) -> ListedModel {
        ListedModel {
            model: Model {
                id: "m1".to_owned(),
                provider_id: "p1".to_owned(),
                name: name.to_owned(),
                capabilities: ModelCapabilities {
                    reasoning,
                    input,
                    ..Default::default()
                },
                limit: ModelLimit {
                    context,
                    input: None,
                    output: 8_192.0,
                },
                ..Default::default()
            },
            provider: Provider {
                id: "p1".to_owned(),
                name: provider_name.to_owned(),
                ..Default::default()
            },
            name: name.to_owned(),
            latest,
        }
    }

    #[test]
    fn formats_full_tooltip_with_tags_inputs_reasoning_and_grouped_context() {
        let lang = test_language();
        let model = sample_model(
            "Claude Sonnet 4",
            "Anthropic",
            true,
            true,
            200_000.0,
            ModelModalities {
                text: true,
                audio: false,
                image: true,
                video: false,
                pdf: true,
            },
        );

        let desc = model_tooltip_description(&model, &lang, true);
        assert_eq!(
            desc,
            [
                "Model: Claude Sonnet 4 (Latest, Free)",
                "Provider: Anthropic",
                "Inputs: Text, Image, PDF",
                "Reasoning: Supported",
                "Context: 200,000",
            ]
            .join("\n")
        );
    }

    #[test]
    fn omits_inputs_line_and_tags_when_absent_and_formats_million_context() {
        let lang = test_language();
        let model = sample_model(
            "Small Model",
            "OpenAI",
            false,
            false,
            1_048_576.0,
            ModelModalities::default(),
        );

        let desc = model_tooltip_description(&model, &lang, false);
        assert_eq!(
            desc,
            [
                "Model: Small Model",
                "Provider: OpenAI",
                "Reasoning: None",
                "Context: 1,048,576",
            ]
            .join("\n")
        );
    }

    #[test]
    fn preserves_input_modality_order_and_single_tag_variants() {
        let lang = test_language();
        let all_inputs = ModelModalities {
            text: true,
            audio: true,
            image: true,
            video: true,
            pdf: true,
        };
        let model = sample_model("Omni", "Google", false, true, 128_000.0, all_inputs);

        let desc = model_tooltip_description(&model, &lang, true);
        assert_eq!(
            desc,
            [
                "Model: Omni (Free)",
                "Provider: Google",
                "Inputs: Text, Audio, Image, Video, PDF",
                "Reasoning: Supported",
                "Context: 128,000",
            ]
            .join("\n")
        );
    }

    #[test]
    fn format_locale_number_handles_edge_cases() {
        assert_eq!(format_locale_number(0.0), "0");
        assert_eq!(format_locale_number(-0.0), "0");
        assert_eq!(format_locale_number(999.0), "999");
        assert_eq!(format_locale_number(1_000.0), "1,000");
        assert_eq!(format_locale_number(1_234.5), "1,234.5");
        assert_eq!(format_locale_number(-12_345.0), "-12,345");
    }
}
