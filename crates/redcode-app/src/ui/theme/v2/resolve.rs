//! 1:1 port of `packages/ui/src/theme/v2/resolve.ts`.

use std::collections::BTreeMap;

use anyhow::{Result, bail};

use super::super::color::{
    ShiftOptions, generate_neutral_scale, hex_to_oklch, oklch_to_hex, shift,
};
use super::super::types::{
    DesktopTheme, HexColor, OklchColor, ResolvedV2Theme, ThemeVariant, V2ColorValue,
};
use super::default_primitives::v2_primitives_default_map;
use super::foreground::map_v2_foreground;
use super::mapping::{map_v2_semantics, merge_v2_tokens};

const V2_STEPS: [u16; 12] = [
    100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 1100, 1200,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedV2ThemePair {
    pub light: ResolvedV2Theme,
    pub dark: ResolvedV2Theme,
}

struct PaletteInput {
    neutral: HexColor,
    ink: HexColor,
    accent: HexColor,
    success: HexColor,
    warning: HexColor,
    error: HexColor,
    info: HexColor,
    interactive: HexColor,
}

fn clamp(v: f64, min: f64, max: f64) -> f64 {
    v.clamp(min, max)
}

/// v2 ramps: 100 = lightest, 1200 = darkest — wider spread than v1 `generateScale`.
fn generate_v2_hue_scale(seed: &str, is_dark: bool) -> Vec<HexColor> {
    let base = hex_to_oklch(seed);
    let chroma_boost = if is_dark { 1.0 } else { 1.05 };

    let light_steps = [
        0.99,
        0.965,
        0.93,
        0.885,
        0.835,
        clamp(base.l, 0.48, 0.72),
        clamp(base.l - 0.07, 0.4, 0.64),
        clamp(base.l - 0.14, 0.32, 0.55),
        clamp(base.l - 0.21, 0.24, 0.46),
        clamp(base.l - 0.28, 0.17, 0.38),
        clamp(base.l - 0.34, 0.12, 0.3),
        clamp(base.l - 0.4, 0.08, 0.22),
    ];

    let chroma_multipliers = [
        0.28, 0.48, 0.68, 0.86, 1.02, 1.28, 1.34, 1.28, 1.18, 1.08, 0.98, 0.88,
    ];

    light_steps
        .iter()
        .enumerate()
        .map(|(i, &l)| {
            oklch_to_hex(OklchColor {
                l,
                c: base.c * chroma_multipliers[i] * chroma_boost,
                h: base.h,
            })
        })
        .collect()
}

/// Grey ramp: 100 = lightest, 1200 = darkest. Derived from palette neutral -> ink like v1.
fn generate_v2_neutral_scale(neutral: &str, ink: &str, is_dark: bool) -> Vec<HexColor> {
    let mut scale = generate_neutral_scale(neutral, is_dark, Some(ink));
    if is_dark {
        scale.reverse();
    }
    scale
}

fn assign_hue_ramp(
    tokens: &mut BTreeMap<String, V2ColorValue>,
    prefix: &str,
    scale: &[HexColor],
) {
    for (i, &step) in V2_STEPS.iter().enumerate() {
        tokens.insert(format!("v2-{prefix}-{step}"), scale[i].clone());
    }
}

fn read_palette(variant: &ThemeVariant) -> Result<PaletteInput> {
    if let Some(palette) = &variant.palette {
        return Ok(PaletteInput {
            neutral: palette.neutral.clone(),
            ink: palette.ink.clone(),
            accent: palette
                .accent
                .clone()
                .unwrap_or_else(|| palette.info.clone()),
            success: palette.success.clone(),
            warning: palette.warning.clone(),
            error: palette.error.clone(),
            info: palette.info.clone(),
            interactive: palette
                .interactive
                .clone()
                .unwrap_or_else(|| palette.primary.clone()),
        });
    }

    if let Some(seeds) = &variant.seeds {
        return Ok(PaletteInput {
            neutral: seeds.neutral.clone(),
            ink: seeds.neutral.clone(),
            accent: seeds.info.clone(),
            success: seeds.success.clone(),
            warning: seeds.warning.clone(),
            error: seeds.error.clone(),
            info: seeds.info.clone(),
            interactive: seeds.interactive.clone(),
        });
    }

    bail!("Theme variant requires `palette` or `seeds`")
}

/// Build v2 primitive ramps (100 = lightest). Alpha ramps are static in `v2/styles/colors.css`.
pub fn generate_v2_primitives(
    variant: &ThemeVariant,
    is_dark: bool,
) -> Result<BTreeMap<String, V2ColorValue>> {
    let colors = read_palette(variant)?;
    let grey = generate_v2_neutral_scale(&colors.neutral, &colors.ink, is_dark);
    let blue = generate_v2_hue_scale(&colors.interactive, is_dark);
    let green = generate_v2_hue_scale(&colors.success, is_dark);
    let yellow = generate_v2_hue_scale(&colors.warning, is_dark);
    let red = generate_v2_hue_scale(&colors.error, is_dark);
    let purple = generate_v2_hue_scale(&colors.accent, is_dark);
    let pink = generate_v2_hue_scale(&colors.info, is_dark);
    let orange_seed = shift(
        &colors.warning,
        ShiftOptions {
            h: Some(-22.0),
            l: Some(-0.082),
            c: Some(0.94),
        },
    );
    let orange = generate_v2_hue_scale(&orange_seed, is_dark);
    let cyan_seed = shift(
        &colors.info,
        ShiftOptions {
            h: Some(-12.0),
            l: Some(0.128),
            c: Some(1.12),
        },
    );
    let cyan = generate_v2_hue_scale(&cyan_seed, is_dark);

    let mut out = v2_primitives_default_map();
    assign_hue_ramp(&mut out, "grey", &grey);
    assign_hue_ramp(&mut out, "blue", &blue);
    assign_hue_ramp(&mut out, "green", &green);
    assign_hue_ramp(&mut out, "yellow", &yellow);
    assign_hue_ramp(&mut out, "red", &red);
    assign_hue_ramp(&mut out, "purple", &purple);
    assign_hue_ramp(&mut out, "pink", &pink);
    assign_hue_ramp(&mut out, "orange", &orange);
    assign_hue_ramp(&mut out, "cyan", &cyan);
    Ok(out)
}

pub fn resolve_theme_variant_v2(
    variant: &ThemeVariant,
    is_dark: bool,
) -> Result<ResolvedV2Theme> {
    let primitives = generate_v2_primitives(variant, is_dark)?;
    let semantics = map_v2_semantics(is_dark);
    let ink = read_palette(variant)?.ink;
    let foreground = map_v2_foreground(&ink, is_dark, &primitives, variant.overrides.as_ref())?;
    let empty_overrides = BTreeMap::new();
    let v2_overrides = variant.v2_overrides.as_ref().unwrap_or(&empty_overrides);

    Ok(merge_v2_tokens(&[
        &primitives,
        &semantics,
        &foreground,
        v2_overrides,
    ]))
}

pub fn resolve_theme_v2(theme: &DesktopTheme) -> Result<ResolvedV2ThemePair> {
    Ok(ResolvedV2ThemePair {
        light: resolve_theme_variant_v2(&theme.light, false)?,
        dark: resolve_theme_variant_v2(&theme.dark, true)?,
    })
}

pub fn theme_v2_to_css(tokens: &ResolvedV2Theme) -> String {
    tokens
        .iter()
        .map(|(key, value)| format!("--{key}: {value};"))
        .collect::<Vec<_>>()
        .join("\n  ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::color::contrast_ratio;
    use crate::ui::theme::types::ThemePaletteColors;
    use regex::Regex;

    const NORD_JSON: &str = r##"{
      "$schema": "https://opencode.ai/desktop-theme.json",
      "name": "Nord",
      "id": "nord",
      "light": {
        "palette": {
          "neutral": "#eceff4",
          "ink": "#2e3440",
          "primary": "#5e81ac",
          "accent": "#bf616a",
          "success": "#8fbcbb",
          "warning": "#d08770",
          "error": "#bf616a",
          "info": "#81a1c1",
          "diffAdd": "#a3be8c",
          "diffDelete": "#bf616a"
        },
        "overrides": {
          "syntax-comment": "#6b7282",
          "syntax-keyword": "#5e81ac",
          "syntax-string": "#6f8758",
          "syntax-primitive": "#5e81ac",
          "syntax-constant": "#8d6886"
        }
      },
      "dark": {
        "palette": {
          "neutral": "#2e3440",
          "ink": "#e5e9f0",
          "primary": "#88c0d0",
          "accent": "#d57780",
          "success": "#a3be8c",
          "warning": "#d08770",
          "error": "#bf616a",
          "info": "#81a1c1",
          "diffAdd": "#81a1c1",
          "diffDelete": "#bf616a"
        },
        "overrides": {
          "syntax-comment": "#616e88",
          "syntax-keyword": "#81a1c1",
          "syntax-primitive": "#88c0d0",
          "syntax-constant": "#b48ead"
        }
      }
    }"##;

    fn nord_theme() -> DesktopTheme {
        serde_json::from_str(NORD_JSON).expect("valid nord theme json")
    }

    fn application_theme() -> DesktopTheme {
        let role = |name: &str| format!("var(--reddb-color-{name})");
        let mix = |a: &str, percent: u32, b: &str| format!("color-mix(in srgb, {a} {percent}%, {b})");
        let ink = |percent: u32, over: &str| mix(&role("foreground"), percent, over);
        let feedback = |tone: &str, part: &str| role(&format!("feedback-{tone}-{part}"));

        let foreground = role("foreground");
        let background = role("background");
        let muted = role("ink-muted");
        let base = role("elevation-base-surface");
        let raised = role("elevation-raised-surface");
        let sunken = role("elevation-sunken-surface");

        let build_variant = |dark: bool| {
            let mut v2 = BTreeMap::new();

            // Greys
            v2.insert("v2-grey-50".to_owned(), role("neutral-0"));
            v2.insert("v2-grey-100".to_owned(), role("neutral-50"));
            v2.insert("v2-grey-200".to_owned(), role("neutral-100"));
            v2.insert(
                "v2-grey-300".to_owned(),
                mix(&role("neutral-100"), 50, &role("neutral-200")),
            );
            v2.insert("v2-grey-400".to_owned(), role("neutral-200"));
            v2.insert("v2-grey-500".to_owned(), role("neutral-300"));
            v2.insert("v2-grey-600".to_owned(), role("neutral-400"));
            v2.insert("v2-grey-700".to_owned(), role("neutral-500"));
            v2.insert("v2-grey-800".to_owned(), role("neutral-600"));
            v2.insert("v2-grey-900".to_owned(), role("neutral-700"));
            v2.insert("v2-grey-1000".to_owned(), role("neutral-800"));
            v2.insert("v2-grey-1100".to_owned(), role("neutral-900"));
            v2.insert("v2-grey-1200".to_owned(), role("neutral-950"));

            // Layers
            v2.insert(
                "v2-background-bg-layer-01".to_owned(),
                ink(if dark { 8 } else { 5 }, &base),
            );
            v2.insert(
                "v2-background-bg-layer-02".to_owned(),
                ink(if dark { 12 } else { 9 }, &base),
            );
            v2.insert(
                "v2-background-bg-layer-03".to_owned(),
                ink(if dark { 20 } else { 18 }, &base),
            );
            v2.insert(
                "v2-background-bg-layer-04".to_owned(),
                ink(if dark { 32 } else { 30 }, &base),
            );

            // Background / Text / Icon / Border / Overlay / State / Status / Agent
            v2.insert("v2-background-bg-deep".to_owned(), sunken.clone());
            v2.insert("v2-background-bg-base".to_owned(), base.clone());
            v2.insert("v2-background-bg-inverse".to_owned(), foreground.clone());
            v2.insert(
                "v2-background-bg-contrast".to_owned(),
                ink(if dark { 78 } else { 90 }, &background),
            );
            v2.insert(
                "v2-background-bg-icon-button-contrast".to_owned(),
                ink(if dark { 78 } else { 90 }, &background),
            );
            v2.insert(
                "v2-background-bg-button-neutral".to_owned(),
                if dark {
                    ink(6, "transparent")
                } else {
                    raised.clone()
                },
            );
            v2.insert("v2-background-bg-accent".to_owned(), role("primary"));
            v2.insert(
                "v2-background-bg-code-path".to_owned(),
                feedback("info", "surface"),
            );

            v2.insert("v2-text-text-base".to_owned(), foreground.clone());
            v2.insert("v2-text-text-muted".to_owned(), muted.clone());
            v2.insert("v2-text-text-faint".to_owned(), muted.clone());
            v2.insert("v2-text-text-inverse".to_owned(), background.clone());
            v2.insert("v2-text-text-contrast".to_owned(), background.clone());
            v2.insert("v2-text-text-accent".to_owned(), role("primary-text"));
            v2.insert("v2-text-text-accent-hover".to_owned(), foreground.clone());
            v2.insert(
                "v2-text-text-code-accent".to_owned(),
                feedback("info", "foreground"),
            );
            v2.insert(
                "v2-text-text-code-path".to_owned(),
                feedback("info", "foreground"),
            );

            v2.insert("v2-icon-icon-base".to_owned(), muted.clone());
            v2.insert("v2-icon-icon-muted".to_owned(), mix(&muted, 72, &background));
            v2.insert("v2-icon-icon-faint".to_owned(), mix(&muted, 52, &background));
            v2.insert("v2-icon-icon-inverse".to_owned(), background.clone());
            v2.insert("v2-icon-icon-contrast".to_owned(), background.clone());
            v2.insert("v2-icon-icon-accent".to_owned(), foreground.clone());
            v2.insert("v2-icon-icon-accent-hover".to_owned(), foreground.clone());

            v2.insert("v2-border-border-muted".to_owned(), role("muted"));
            v2.insert(
                "v2-border-border-base".to_owned(),
                role("elevation-base-border"),
            );
            v2.insert("v2-border-border-strong".to_owned(), role("control-edge"));
            v2.insert("v2-border-border-inverse".to_owned(), foreground.clone());
            v2.insert("v2-border-border-focus".to_owned(), role("focus"));

            v2.insert(
                "v2-overlay-simple-overlay-hover".to_owned(),
                ink(8, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-overlay-pressed".to_owned(),
                ink(12, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-overlay-contrast-hover".to_owned(),
                mix(&background, 14, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-overlay-contrast-pressed".to_owned(),
                mix(&background, 24, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-overlay-scrim".to_owned(),
                mix(&role("scrim"), if dark { 60 } else { 40 }, "transparent"),
            );
            v2.insert(
                "v2-overlay-gradient-depth-overlay-depth-top".to_owned(),
                background.clone(),
            );
            v2.insert(
                "v2-overlay-gradient-depth-overlay-depth-bot".to_owned(),
                mix(&background, 0, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-tab-active-scrim".to_owned(),
                mix(&base, 0, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-tab-hover-scrim".to_owned(),
                mix(&base, 0, "transparent"),
            );
            v2.insert(
                "v2-overlay-simple-tab-scrim".to_owned(),
                mix(&sunken, 0, "transparent"),
            );

            for (state, tone) in [
                ("success", "success"),
                ("warning", "warning"),
                ("danger", "danger"),
                ("info", "info"),
            ] {
                v2.insert(format!("v2-state-bg-{state}"), feedback(tone, "surface"));
                v2.insert(format!("v2-state-fg-{state}"), feedback(tone, "foreground"));
                v2.insert(format!("v2-state-border-{state}"), feedback(tone, "border"));
            }

            v2.insert(
                "v2-status-attention".to_owned(),
                feedback("warning", "foreground"),
            );
            v2.insert("v2-status-working".to_owned(), feedback("info", "foreground"));
            v2.insert("v2-status-queued".to_owned(), muted.clone());
            v2.insert("v2-status-failed".to_owned(), feedback("danger", "foreground"));
            v2.insert("v2-status-done".to_owned(), foreground.clone());

            for (name, color) in [
                ("build", role("primary")),
                ("plan", role("series-5")),
                ("explore", role("series-1")),
                ("review", feedback("success", "foreground")),
                ("writer", role("series-4")),
            ] {
                v2.insert(format!("v2-agent-{name}-solid"), color.clone());
                v2.insert(
                    format!("v2-agent-{name}-border"),
                    mix(&color, 24, "transparent"),
                );
                v2.insert(
                    format!("v2-agent-{name}-background"),
                    mix(&color, 8, "transparent"),
                );
            }

            let palette = if dark {
                ThemePaletteColors {
                    neutral: "#12141b".to_owned(),
                    ink: "#f4f5f7".to_owned(),
                    primary: "#ff2056".to_owned(),
                    success: "#4ade80".to_owned(),
                    warning: "#fbbf24".to_owned(),
                    error: "#ff7899".to_owned(),
                    info: "#57a9ff".to_owned(),
                    accent: None,
                    interactive: Some("#57a9ff".to_owned()),
                    diff_add: Some("#4ade80".to_owned()),
                    diff_delete: Some("#ff6389".to_owned()),
                }
            } else {
                ThemePaletteColors {
                    neutral: "#f4f5f7".to_owned(),
                    ink: "#07080a".to_owned(),
                    primary: "#ff2056".to_owned(),
                    success: "#329556".to_owned(),
                    warning: "#a47d18".to_owned(),
                    error: "#ad163a".to_owned(),
                    info: "#4586ca".to_owned(),
                    accent: None,
                    interactive: Some("#305e8e".to_owned()),
                    diff_add: Some("#329556".to_owned()),
                    diff_delete: Some("#d11a46".to_owned()),
                }
            };

            let mut overrides = BTreeMap::new();
            overrides.insert("text-weak".to_owned(), muted.clone());

            ThemeVariant {
                seeds: None,
                palette: Some(palette),
                overrides: Some(overrides),
                v2_overrides: Some(v2),
            }
        };

        DesktopTheme {
            schema: None,
            name: "Redcode".to_owned(),
            id: "application".to_owned(),
            light: build_variant(false),
            dark: build_variant(true),
        }
    }

    fn resolve_var<'a>(tokens: &'a ResolvedV2Theme, value: &'a str) -> &'a str {
        if let Some(rest) = value.strip_prefix("var(--")
            && let Some(key) = rest.strip_suffix(')')
        {
            return resolve_var(tokens, tokens.get(key).expect("referenced token exists"));
        }
        value
    }

    fn expect_icon_emphasis(tokens: &ResolvedV2Theme) {
        let background = resolve_var(tokens, &tokens["v2-background-bg-base"]);
        let contrast = |role: &str| {
            let fg = resolve_var(tokens, &tokens[&format!("v2-icon-icon-{role}")]);
            contrast_ratio(fg, background)
        };
        assert!(contrast("faint") < contrast("muted"));
        assert!(contrast("muted") < contrast("base"));
    }

    // --- application theme ---

    #[test]
    fn application_theme_semantics_resolve_from_design_system_roles_not_literals() {
        let app = application_theme();
        let resolved = resolve_theme_v2(&app).unwrap();
        let semantic_re =
            Regex::new(r"^v2-(background|text|icon|border|overlay|state|status|agent)-").unwrap();
        let literal_re = Regex::new(r"(?i)#[0-9a-f]{3,8}\b|rgba?\(").unwrap();

        for tokens in [&resolved.light, &resolved.dark] {
            let semantic: Vec<(&String, &String)> = tokens
                .iter()
                .filter(|(name, _)| semantic_re.is_match(name))
                .collect();
            assert!(semantic.len() > 50);
            for (name, value) in semantic {
                assert!(
                    !literal_re.is_match(value),
                    "semantic token {name} unexpectedly contained literal color: {value}"
                );
            }
        }
    }

    #[test]
    fn application_theme_layers_read_as_ink_over_surface() {
        let tokens = resolve_theme_v2(&application_theme()).unwrap().dark;
        assert_eq!(
            tokens["v2-background-bg-base"],
            "var(--reddb-color-elevation-base-surface)"
        );
        assert!(tokens["v2-background-bg-layer-01"].contains("var(--reddb-color-foreground)"));
    }

    #[test]
    fn application_theme_hover_and_pressed_are_quiet_control_fills() {
        let tokens = resolve_theme_v2(&application_theme()).unwrap().light;
        assert!(tokens["v2-overlay-simple-overlay-hover"].contains("8%"));
        assert!(tokens["v2-overlay-simple-overlay-pressed"].contains("12%"));
    }

    // --- icon emphasis ---

    #[test]
    fn custom_theme_fallbacks_preserve_icon_emphasis() {
        let theme = nord_theme();
        for dark in [false, true] {
            let base = if dark { &theme.dark } else { &theme.light };
            let variant = ThemeVariant {
                v2_overrides: None,
                ..base.clone()
            };
            let tokens = resolve_theme_variant_v2(&variant, dark).unwrap();
            expect_icon_emphasis(&tokens);
        }
    }

    // --- session status tokens ---

    #[test]
    fn built_in_and_custom_themes_define_every_status_role() {
        let app = application_theme();
        let theme = nord_theme();
        let roles = [
            "v2-status-attention",
            "v2-status-working",
            "v2-status-queued",
            "v2-status-failed",
            "v2-status-done",
        ];

        for dark in [false, true] {
            let built_in_pair = resolve_theme_v2(&app).unwrap();
            let built_in = if dark {
                &built_in_pair.dark
            } else {
                &built_in_pair.light
            };
            let base = if dark { &theme.dark } else { &theme.light };
            let custom = resolve_theme_variant_v2(
                &ThemeVariant {
                    v2_overrides: None,
                    ..base.clone()
                },
                dark,
            )
            .unwrap();

            for tokens in [built_in, &custom] {
                let missing: Vec<&str> = roles
                    .iter()
                    .copied()
                    .filter(|role| tokens.get(*role).is_none_or(String::is_empty))
                    .collect();
                assert!(missing.is_empty(), "missing roles: {missing:?}");
            }

            // Waiting on the user is never the error color.
            assert_ne!(built_in["v2-status-attention"], built_in["v2-status-failed"]);
            assert_ne!(custom["v2-status-attention"], custom["v2-status-failed"]);
        }
    }

    // --- contrast icon-button tokens ---

    #[test]
    fn custom_themes_without_icon_button_token_receive_fallback() {
        let theme = nord_theme();
        for dark in [false, true] {
            let tokens = resolve_theme_variant_v2(
                &ThemeVariant {
                    v2_overrides: None,
                    ..theme.dark.clone()
                },
                dark,
            )
            .unwrap();
            let expected = if dark {
                "var(--v2-grey-400)"
            } else {
                "var(--v2-background-bg-contrast)"
            };
            assert_eq!(tokens["v2-background-bg-icon-button-contrast"], expected);
            assert!(theme_v2_to_css(&tokens).contains(&format!(
                "--v2-background-bg-icon-button-contrast: {expected};"
            )));
        }
    }

    #[test]
    fn custom_themes_can_override_icon_button_background_independently() {
        let theme = nord_theme();
        let mut v2_overrides = theme.dark.v2_overrides.clone().unwrap_or_default();
        v2_overrides.insert(
            "v2-background-bg-icon-button-contrast".to_owned(),
            "#dddddd".to_owned(),
        );
        let tokens = resolve_theme_variant_v2(
            &ThemeVariant {
                v2_overrides: Some(v2_overrides),
                ..theme.dark.clone()
            },
            true,
        )
        .unwrap();

        assert_eq!(tokens["v2-background-bg-icon-button-contrast"], "#dddddd");
        assert_eq!(tokens["v2-background-bg-contrast"], "var(--v2-grey-700)");
    }
}
