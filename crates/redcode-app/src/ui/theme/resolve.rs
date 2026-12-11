//! 1:1 port of `packages/ui/src/theme/resolve.ts`.

use anyhow::{Result, bail};

use crate::ui::theme::color::{
    ShiftOptions, blend, generate_neutral_scale, generate_scale, hex_to_oklch, hex_to_rgb, shift,
    with_alpha,
};
use crate::ui::theme::types::{ColorValue, DesktopTheme, HexColor, ResolvedTheme, ThemeVariant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedThemePair {
    pub light: ResolvedTheme,
    pub dark: ResolvedTheme,
}

struct ThemeColors {
    compact: bool,
    neutral: HexColor,
    ink: Option<HexColor>,
    primary: HexColor,
    accent: HexColor,
    success: HexColor,
    warning: HexColor,
    error: HexColor,
    info: HexColor,
    interactive: HexColor,
    diff_add: Option<HexColor>,
    diff_delete: Option<HexColor>,
}

struct SurfaceAlpha {
    base: f64,
    weak: f64,
    weaker: f64,
    strong: f64,
    stronger: f64,
}

struct SurfaceScale {
    base: ColorValue,
    weak: ColorValue,
    weaker: ColorValue,
    strong: ColorValue,
    stronger: ColorValue,
}

fn get_colors(variant: &ThemeVariant) -> Result<ThemeColors> {
    if variant.palette.is_some() && variant.seeds.is_some() {
        bail!("Theme variant cannot define both `palette` and `seeds`");
    }

    if let Some(palette) = &variant.palette {
        return Ok(ThemeColors {
            compact: true,
            neutral: palette.neutral.clone(),
            ink: Some(palette.ink.clone()),
            primary: palette.primary.clone(),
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
            diff_add: palette.diff_add.clone(),
            diff_delete: palette.diff_delete.clone(),
        });
    }

    if let Some(seeds) = &variant.seeds {
        return Ok(ThemeColors {
            compact: false,
            neutral: seeds.neutral.clone(),
            ink: None,
            primary: seeds.primary.clone(),
            accent: seeds.info.clone(),
            success: seeds.success.clone(),
            warning: seeds.warning.clone(),
            error: seeds.error.clone(),
            info: seeds.info.clone(),
            interactive: seeds.interactive.clone(),
            diff_add: Some(seeds.diff_add.clone()),
            diff_delete: Some(seeds.diff_delete.clone()),
        });
    }

    bail!("Theme variant requires `palette` or `seeds`")
}

fn generate_neutral_alpha_scale(neutral_scale: &[HexColor], is_dark: bool) -> Vec<HexColor> {
    let alphas = if is_dark {
        [
            0.038, 0.066, 0.1, 0.142, 0.19, 0.252, 0.334, 0.446, 0.58, 0.718, 0.854, 0.985,
        ]
    } else {
        [
            0.03, 0.06, 0.1, 0.145, 0.2, 0.265, 0.35, 0.47, 0.61, 0.74, 0.86, 0.97,
        ]
    };

    alphas
        .iter()
        .map(|&alpha| blend(&neutral_scale[11], &neutral_scale[0], alpha))
        .collect()
}

fn get_hex(value: Option<&String>) -> Option<&str> {
    value.map(String::as_str).filter(|v| v.starts_with('#'))
}

fn lum(hex: &str) -> f64 {
    let rgb = hex_to_rgb(hex);
    let lift = |v: f64| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };

    0.2126 * lift(rgb.r) + 0.7152 * lift(rgb.g) + 0.0722 * lift(rgb.b)
}

fn hit(a: &str, b: &str) -> f64 {
    let x = lum(a);
    let y = lum(b);
    let light = x.max(y);
    let dark = x.min(y);

    (light + 0.05) / (dark + 0.05)
}

fn on(fill: &str) -> HexColor {
    if hit("#ffffff", fill) > hit("#000000", fill) {
        "#ffffff".to_owned()
    } else {
        "#000000".to_owned()
    }
}

pub fn resolve_theme_variant(variant: &ThemeVariant, is_dark: bool) -> Result<ResolvedTheme> {
    let colors = get_colors(variant)?;
    let empty_overrides = ResolvedTheme::new();
    let overrides = variant.overrides.as_ref().unwrap_or(&empty_overrides);

    let neutral = generate_neutral_scale(&colors.neutral, is_dark, colors.ink.as_deref());
    let primary = generate_scale(&colors.primary, is_dark);
    let accent = generate_scale(&colors.accent, is_dark);
    let success = generate_scale(&colors.success, is_dark);
    let warning = generate_scale(&colors.warning, is_dark);
    let error = generate_scale(&colors.error, is_dark);
    let info = generate_scale(&colors.info, is_dark);
    let interactive = generate_scale(&colors.interactive, is_dark);

    let amber = generate_scale(
        &shift(
            &colors.warning,
            if is_dark {
                ShiftOptions {
                    h: Some(-16.0),
                    l: Some(-0.058),
                    c: Some(1.14),
                }
            } else {
                ShiftOptions {
                    h: Some(-22.0),
                    l: Some(-0.082),
                    c: Some(0.94),
                }
            },
        ),
        is_dark,
    );

    let blue = generate_scale(
        &shift(
            &colors.interactive,
            ShiftOptions {
                h: Some(-12.0),
                l: Some(0.128),
                c: Some(1.12),
            },
        ),
        is_dark,
    );

    let diff_add_seed = colors.diff_add.clone().unwrap_or_else(|| {
        shift(
            &colors.success,
            ShiftOptions {
                c: Some(if is_dark { 0.7 } else { 0.55 }),
                l: Some(if is_dark { -0.18 } else { 0.14 }),
                h: None,
            },
        )
    });
    let diff_add = generate_scale(&diff_add_seed, is_dark);

    let diff_delete_seed = colors.diff_delete.clone().unwrap_or_else(|| {
        shift(
            &colors.error,
            ShiftOptions {
                c: Some(if is_dark { 0.82 } else { 0.7 }),
                l: Some(if is_dark { -0.08 } else { 0.08 }),
                h: None,
            },
        )
    });
    let diff_delete = generate_scale(&diff_delete_seed, is_dark);

    let ink = colors.ink.as_deref().unwrap_or(&colors.neutral);
    let tint = colors.compact.then(|| hex_to_oklch(ink));

    let body = tint.map(|t| {
        shift(
            ink,
            ShiftOptions {
                l: Some(if is_dark {
                    (0.88 - t.l).max(0.0) * 0.4
                } else {
                    -(t.l - 0.18).max(0.0) * 0.24
                }),
                c: Some(if is_dark { 1.04 } else { 1.02 }),
                h: None,
            },
        )
    });

    let background_override = overrides.get("background-base");
    let background_hex = get_hex(background_override);
    let overlay =
        background_override.is_some_and(|v| !v.is_empty()) && background_hex.is_none();

    let content = |seed: &str, scale: &[HexColor]| -> HexColor {
        let base = hex_to_oklch(seed);
        let value = if is_dark && base.l > 0.84 {
            shift(
                seed,
                ShiftOptions {
                    c: Some(1.18),
                    l: None,
                    h: None,
                },
            )
        } else {
            scale[10].clone()
        };

        shift(
            &value,
            ShiftOptions {
                l: Some(if is_dark { 0.034 } else { -0.024 }),
                c: Some(if is_dark { 1.3 } else { 1.18 }),
                h: None,
            },
        )
    };

    let modified = || -> HexColor {
        let fallback = if is_dark { "#ffba92" } else { "#FF8C00" };
        if !colors.compact {
            return fallback.to_owned();
        }
        let warning_hue = hex_to_oklch(&colors.warning).h;
        let delete_hue = hex_to_oklch(colors.diff_delete.as_deref().unwrap_or(&colors.error)).h;
        let delta = (((delete_hue - warning_hue) % 360.0 + 540.0) % 360.0 - 180.0).abs();

        if delta < 48.0 {
            return fallback.to_owned();
        }

        content(&colors.warning, &warning)
    };

    let background = background_hex.unwrap_or(&neutral[0]);

    let alpha_tone = |color: &str, alpha: f64| -> ColorValue {
        if overlay {
            with_alpha(color, alpha)
        } else {
            blend(color, background, alpha)
        }
    };

    let border_tone = |light: f64, dark: f64| -> ColorValue {
        let alpha = if is_dark {
            (dark + 0.024 + if colors.compact { 0.08 } else { 0.0 }).min(1.0)
        } else {
            (light + 0.024).min(1.0)
        };
        alpha_tone(ink, alpha)
    };

    let surface = |seed: &str, alpha: SurfaceAlpha| -> SurfaceScale {
        SurfaceScale {
            base: alpha_tone(seed, alpha.base),
            weak: alpha_tone(seed, alpha.weak),
            weaker: alpha_tone(seed, alpha.weaker),
            strong: alpha_tone(seed, alpha.strong),
            stronger: alpha_tone(seed, alpha.stronger),
        }
    };

    let diff_hidden_seed = if is_dark {
        shift(
            &colors.interactive,
            ShiftOptions {
                c: Some(0.55),
                l: Some(0.0),
                h: None,
            },
        )
    } else {
        shift(
            &colors.interactive,
            ShiftOptions {
                c: Some(0.45),
                l: Some(0.08),
                h: None,
            },
        )
    };
    let diff_hidden_surface = surface(
        &diff_hidden_seed,
        if is_dark {
            SurfaceAlpha {
                base: 0.14,
                weak: 0.08,
                weaker: 0.18,
                strong: 0.26,
                stronger: 0.42,
            }
        } else {
            SurfaceAlpha {
                base: 0.12,
                weak: 0.08,
                weaker: 0.16,
                strong: 0.24,
                stronger: 0.36,
            }
        },
    );

    let neutral_alpha = generate_neutral_alpha_scale(&neutral, is_dark);
    let brandb = &primary[8];
    let brandh = &primary[9];
    let interb = &interactive[if is_dark { 6 } else { 4 }];
    let interh = &interactive[if is_dark { 7 } else { 5 }];
    let interw = &interactive[if is_dark { 5 } else { 3 }];
    let succb = &success[if is_dark { 6 } else { 4 }];
    let succw = &success[if is_dark { 5 } else { 3 }];
    let succs = &success[10];
    let warnb = &warning[if is_dark { 6 } else { 4 }];
    let warnw = &warning[if is_dark { 5 } else { 3 }];
    let warns = &warning[10];
    let critb = &error[if is_dark { 6 } else { 4 }];
    let critw = &error[if is_dark { 5 } else { 3 }];
    let crits = &error[10];
    let infob = &info[if is_dark { 6 } else { 4 }];
    let infow = &info[if is_dark { 5 } else { 3 }];
    let infos = &info[10];

    let mut tokens = ResolvedTheme::new();
    let mut set = |key: &str, value: String| {
        tokens.insert(key.to_owned(), value);
    };

    set("background-base", neutral[0].clone());
    set("background-weak", neutral[2].clone());
    set("background-strong", neutral[0].clone());
    set(
        "background-stronger",
        if is_dark {
            neutral[1].clone()
        } else {
            "#fcfcfc".to_owned()
        },
    );

    set("surface-base", neutral_alpha[1].clone());
    set("base", neutral_alpha[1].clone());
    set("surface-base-hover", neutral_alpha[2].clone());
    set("surface-base-active", neutral_alpha[2].clone());
    set(
        "surface-base-interactive-active",
        with_alpha(&interactive[2], 0.3),
    );
    set("base2", neutral_alpha[1].clone());
    set("base3", neutral_alpha[1].clone());
    set("surface-inset-base", neutral_alpha[1].clone());
    set("surface-inset-base-hover", neutral_alpha[2].clone());
    let inset_strong = if is_dark {
        with_alpha(&neutral[0], 0.5)
    } else {
        with_alpha(&neutral[3], 0.09)
    };
    set("surface-inset-strong", inset_strong.clone());
    set("surface-inset-strong-hover", inset_strong);
    set("surface-raised-base", neutral_alpha[0].clone());
    set(
        "surface-float-base",
        neutral[if is_dark { 1 } else { 11 }].clone(),
    );
    set(
        "surface-float-base-hover",
        neutral[if is_dark { 2 } else { 10 }].clone(),
    );
    set("surface-raised-base-hover", neutral_alpha[1].clone());
    set("surface-raised-base-active", neutral_alpha[2].clone());
    set(
        "surface-raised-strong",
        if is_dark {
            neutral_alpha[3].clone()
        } else {
            neutral[0].clone()
        },
    );
    set(
        "surface-raised-strong-hover",
        if is_dark {
            neutral_alpha[5].clone()
        } else {
            "#ffffff".to_owned()
        },
    );
    set(
        "surface-raised-stronger",
        if is_dark {
            neutral_alpha[5].clone()
        } else {
            "#ffffff".to_owned()
        },
    );
    set(
        "surface-raised-stronger-hover",
        if is_dark {
            neutral_alpha[6].clone()
        } else {
            "#ffffff".to_owned()
        },
    );
    set("surface-weak", neutral_alpha[2].clone());
    set("surface-weaker", neutral_alpha[3].clone());
    set(
        "surface-strong",
        if is_dark {
            neutral_alpha[6].clone()
        } else {
            "#ffffff".to_owned()
        },
    );
    set(
        "surface-raised-stronger-non-alpha",
        if is_dark {
            neutral[2].clone()
        } else {
            "#ffffff".to_owned()
        },
    );

    set("surface-brand-base", brandb.clone());
    set("surface-brand-hover", brandh.clone());

    set("surface-interactive-base", interb.clone());
    set("surface-interactive-hover", interh.clone());
    set("surface-interactive-weak", interw.clone());
    set("surface-interactive-weak-hover", interb.clone());

    set("surface-success-base", succb.clone());
    set("surface-success-weak", succw.clone());
    set("surface-success-strong", succs.clone());
    set("surface-warning-base", warnb.clone());
    set("surface-warning-weak", warnw.clone());
    set("surface-warning-strong", warns.clone());
    set("surface-critical-base", critb.clone());
    set("surface-critical-weak", critw.clone());
    set("surface-critical-strong", crits.clone());
    set("surface-info-base", infob.clone());
    set("surface-info-weak", infow.clone());
    set("surface-info-strong", infos.clone());

    set(
        "surface-diff-unchanged-base",
        if is_dark {
            neutral[0].clone()
        } else {
            "#ffffff00".to_owned()
        },
    );
    set(
        "surface-diff-skip-base",
        if is_dark {
            neutral_alpha[0].clone()
        } else {
            neutral[1].clone()
        },
    );
    set("surface-diff-hidden-base", diff_hidden_surface.base);
    set("surface-diff-hidden-weak", diff_hidden_surface.weak);
    set("surface-diff-hidden-weaker", diff_hidden_surface.weaker);
    set("surface-diff-hidden-strong", diff_hidden_surface.strong);
    set("surface-diff-hidden-stronger", diff_hidden_surface.stronger);
    set("surface-diff-add-base", diff_add[2].clone());
    set(
        "surface-diff-add-weak",
        diff_add[if is_dark { 3 } else { 1 }].clone(),
    );
    set(
        "surface-diff-add-weaker",
        diff_add[if is_dark { 2 } else { 0 }].clone(),
    );
    set("surface-diff-add-strong", diff_add[4].clone());
    set(
        "surface-diff-add-stronger",
        diff_add[if is_dark { 10 } else { 8 }].clone(),
    );
    set("surface-diff-delete-base", diff_delete[2].clone());
    set(
        "surface-diff-delete-weak",
        diff_delete[if is_dark { 3 } else { 1 }].clone(),
    );
    set(
        "surface-diff-delete-weaker",
        diff_delete[if is_dark { 2 } else { 0 }].clone(),
    );
    set(
        "surface-diff-delete-strong",
        diff_delete[if is_dark { 4 } else { 5 }].clone(),
    );
    set(
        "surface-diff-delete-stronger",
        diff_delete[if is_dark { 10 } else { 8 }].clone(),
    );

    set("input-base", neutral[if is_dark { 1 } else { 0 }].clone());
    set("input-hover", neutral[if is_dark { 2 } else { 1 }].clone());
    set(
        "input-active",
        interactive[if is_dark { 6 } else { 0 }].clone(),
    );
    set(
        "input-selected",
        interactive[if is_dark { 7 } else { 3 }].clone(),
    );
    set(
        "input-focus",
        interactive[if is_dark { 6 } else { 0 }].clone(),
    );
    set("input-disabled", neutral[3].clone());

    let text_base = if let Some(ref body_hex) = body {
        body_hex.clone()
    } else {
        neutral[10].clone()
    };
    let text_weak = if let Some(ref body_hex) = body {
        shift(
            body_hex,
            ShiftOptions {
                l: Some(if is_dark { -0.11 } else { 0.11 }),
                c: Some(0.9),
                h: None,
            },
        )
    } else {
        neutral[8].clone()
    };
    let text_weaker = if let Some(ref body_hex) = body {
        shift(
            body_hex,
            ShiftOptions {
                l: Some(if is_dark { -0.2 } else { 0.21 }),
                c: Some(if is_dark { 0.78 } else { 0.72 }),
                h: None,
            },
        )
    } else {
        neutral[7].clone()
    };
    let text_strong = if let Some(ref body_hex) = body {
        if is_dark {
            blend("#ffffff", body_hex, 0.9)
        } else {
            shift(
                body_hex,
                ShiftOptions {
                    l: Some(-0.07),
                    c: Some(1.04),
                    h: None,
                },
            )
        }
    } else {
        neutral[11].clone()
    };

    set("text-base", text_base.clone());
    set("text-weak", text_weak.clone());
    set("text-weaker", text_weaker);
    set("text-strong", text_strong.clone());
    set(
        "text-invert-base",
        neutral[if is_dark { 10 } else { 1 }].clone(),
    );
    set(
        "text-invert-weak",
        neutral[if is_dark { 8 } else { 2 }].clone(),
    );
    set(
        "text-invert-weaker",
        neutral[if is_dark { 7 } else { 3 }].clone(),
    );
    set(
        "text-invert-strong",
        neutral[if is_dark { 11 } else { 0 }].clone(),
    );
    set(
        "text-interactive-base",
        interactive[if is_dark { 10 } else { 9 }].clone(),
    );
    set("text-on-brand-base", on(brandb));
    set("text-on-interactive-base", on(interb));
    set("text-on-interactive-weak", on(interb));
    set("text-on-success-base", on(succb));
    set("text-on-critical-base", on(critb));
    set("text-on-critical-weak", on(critb));
    set("text-on-critical-strong", on(crits));
    set("text-on-warning-base", on(warnb));
    set("text-on-info-base", on(infob));
    set("text-diff-add-base", diff_add[10].clone());
    set("text-diff-delete-base", diff_delete[9].clone());
    set("text-diff-delete-strong", diff_delete[11].clone());
    set(
        "text-diff-add-strong",
        diff_add[if is_dark { 7 } else { 11 }].clone(),
    );
    set("text-on-info-weak", on(infob));
    set("text-on-info-strong", on(infos));
    set("text-on-warning-weak", on(warnb));
    set("text-on-warning-strong", on(warns));
    set("text-on-success-weak", on(succb));
    set("text-on-success-strong", on(succs));
    set("text-on-brand-weak", on(brandb));
    set("text-on-brand-weaker", on(brandb));
    set("text-on-brand-strong", on(brandh));

    set("button-primary-base", neutral[11].clone());
    set(
        "button-secondary-base",
        neutral[if is_dark { 2 } else { 0 }].clone(),
    );
    set(
        "button-secondary-hover",
        neutral[if is_dark { 3 } else { 1 }].clone(),
    );
    set("button-ghost-hover", neutral_alpha[1].clone());
    set("button-ghost-hover2", neutral_alpha[2].clone());

    let border_base = if colors.compact {
        border_tone(0.22, 0.16)
    } else {
        neutral_alpha[6].clone()
    };
    set("border-base", border_base.clone());
    set(
        "border-hover",
        if colors.compact {
            border_tone(0.28, 0.2)
        } else {
            neutral_alpha[7].clone()
        },
    );
    set(
        "border-active",
        if colors.compact {
            border_tone(0.34, 0.24)
        } else {
            neutral_alpha[8].clone()
        },
    );
    set(
        "border-selected",
        with_alpha(&interactive[8], if is_dark { 0.9 } else { 0.99 }),
    );
    set(
        "border-disabled",
        if colors.compact {
            border_tone(0.18, 0.12)
        } else {
            neutral_alpha[7].clone()
        },
    );
    set(
        "border-focus",
        if colors.compact {
            border_tone(0.34, 0.24)
        } else {
            neutral_alpha[8].clone()
        },
    );
    set(
        "border-weak-base",
        if colors.compact {
            border_tone(0.1, 0.08)
        } else {
            neutral_alpha[if is_dark { 5 } else { 4 }].clone()
        },
    );
    set(
        "border-strong-base",
        if colors.compact {
            border_tone(0.34, 0.24)
        } else {
            neutral_alpha[if is_dark { 7 } else { 6 }].clone()
        },
    );
    set(
        "border-strong-hover",
        if colors.compact {
            border_tone(0.4, 0.28)
        } else {
            neutral_alpha[7].clone()
        },
    );
    set(
        "border-strong-active",
        if colors.compact {
            border_tone(0.46, 0.32)
        } else {
            neutral_alpha[if is_dark { 7 } else { 6 }].clone()
        },
    );
    set("border-strong-selected", with_alpha(&interactive[5], 0.6));
    set(
        "border-strong-disabled",
        if colors.compact {
            border_tone(0.14, 0.1)
        } else {
            neutral_alpha[5].clone()
        },
    );
    set(
        "border-strong-focus",
        if colors.compact {
            border_tone(0.46, 0.32)
        } else {
            neutral_alpha[if is_dark { 7 } else { 6 }].clone()
        },
    );
    set(
        "border-weak-hover",
        if colors.compact {
            border_tone(0.16, 0.12)
        } else {
            neutral_alpha[if is_dark { 6 } else { 5 }].clone()
        },
    );
    set(
        "border-weak-active",
        if colors.compact {
            border_tone(0.22, 0.16)
        } else {
            neutral_alpha[if is_dark { 7 } else { 6 }].clone()
        },
    );
    set(
        "border-weak-selected",
        with_alpha(&interactive[4], if is_dark { 0.6 } else { 0.5 }),
    );
    set(
        "border-weak-disabled",
        if colors.compact {
            border_tone(0.08, 0.06)
        } else {
            neutral_alpha[5].clone()
        },
    );
    set(
        "border-weak-focus",
        if colors.compact {
            border_tone(0.22, 0.16)
        } else {
            neutral_alpha[if is_dark { 7 } else { 6 }].clone()
        },
    );
    set(
        "border-weaker-base",
        if colors.compact {
            border_tone(0.06, 0.04)
        } else {
            neutral_alpha[2].clone()
        },
    );

    set("border-interactive-base", interactive[6].clone());
    set("border-interactive-hover", interactive[7].clone());
    set("border-interactive-active", interactive[8].clone());
    set("border-interactive-selected", interactive[8].clone());
    set("border-interactive-disabled", neutral[7].clone());
    set("border-interactive-focus", interactive[8].clone());

    set("border-success-base", success[6].clone());
    set("border-success-hover", success[7].clone());
    set("border-success-selected", success[8].clone());
    set("border-warning-base", warning[6].clone());
    set("border-warning-hover", warning[7].clone());
    set("border-warning-selected", warning[8].clone());
    set("border-critical-base", error[6].clone());
    set("border-critical-hover", error[7].clone());
    set("border-critical-selected", error[8].clone());
    set("border-info-base", info[6].clone());
    set("border-info-hover", info[7].clone());
    set("border-info-selected", info[8].clone());
    set("border-color", "#ffffff".to_owned());

    let compact_light = colors.compact && !is_dark;
    set(
        "icon-base",
        if compact_light {
            text_weak
        } else {
            neutral[if is_dark { 9 } else { 8 }].clone()
        },
    );
    set(
        "icon-hover",
        if compact_light {
            text_base.clone()
        } else {
            neutral[10].clone()
        },
    );
    set(
        "icon-active",
        if compact_light {
            text_strong.clone()
        } else {
            neutral[11].clone()
        },
    );
    set(
        "icon-selected",
        if compact_light {
            text_strong.clone()
        } else {
            neutral[11].clone()
        },
    );
    set("icon-disabled", neutral[if is_dark { 6 } else { 7 }].clone());
    set(
        "icon-focus",
        if compact_light {
            text_strong
        } else {
            neutral[11].clone()
        },
    );
    set(
        "icon-invert-base",
        if is_dark {
            neutral[0].clone()
        } else {
            "#ffffff".to_owned()
        },
    );
    set(
        "icon-weak-base",
        neutral[if is_dark { 5 } else { 6 }].clone(),
    );
    set(
        "icon-weak-hover",
        neutral[if is_dark { 11 } else { 7 }].clone(),
    );
    set("icon-weak-active", neutral[8].clone());
    set(
        "icon-weak-selected",
        neutral[if is_dark { 8 } else { 9 }].clone(),
    );
    set(
        "icon-weak-disabled",
        neutral[if is_dark { 3 } else { 5 }].clone(),
    );
    set("icon-weak-focus", neutral[8].clone());
    set("icon-strong-base", neutral[11].clone());
    set(
        "icon-strong-hover",
        if is_dark { "#f6f3f3" } else { "#151313" }.to_owned(),
    );
    set(
        "icon-strong-active",
        if is_dark { "#fcfcfc" } else { "#020202" }.to_owned(),
    );
    set(
        "icon-strong-selected",
        if is_dark { "#fdfcfc" } else { "#020202" }.to_owned(),
    );
    set("icon-strong-disabled", neutral[7].clone());
    set(
        "icon-strong-focus",
        if is_dark { "#fdfcfc" } else { "#020202" }.to_owned(),
    );
    set(
        "icon-brand-base",
        if is_dark {
            "#ffffff".to_owned()
        } else {
            neutral[11].clone()
        },
    );
    set("icon-interactive-base", interactive[8].clone());
    set(
        "icon-success-base",
        success[if is_dark { 8 } else { 6 }].clone(),
    );
    set("icon-success-hover", success[9].clone());
    set("icon-success-active", success[10].clone());
    set(
        "icon-warning-base",
        amber[if is_dark { 8 } else { 6 }].clone(),
    );
    set("icon-warning-hover", amber[9].clone());
    set("icon-warning-active", amber[10].clone());
    set(
        "icon-critical-base",
        error[if is_dark { 8 } else { 9 }].clone(),
    );
    set("icon-critical-hover", error[9].clone());
    set("icon-critical-active", error[10].clone());
    set("icon-info-base", info[if is_dark { 8 } else { 6 }].clone());
    set("icon-info-hover", info[if is_dark { 9 } else { 7 }].clone());
    set("icon-info-active", info[10].clone());
    set("icon-on-brand-base", on(brandb));
    set("icon-on-brand-hover", on(brandh));
    set("icon-on-brand-selected", on(brandh));
    set("icon-on-interactive-base", on(interb));

    set("icon-agent-plan-base", info[8].clone());
    set("icon-agent-docs-base", amber[8].clone());
    set("icon-agent-ask-base", blue[8].clone());
    set(
        "icon-agent-build-base",
        interactive[if is_dark { 10 } else { 8 }].clone(),
    );

    set("icon-on-success-base", on(succb));
    set("icon-on-success-hover", on(succs));
    set("icon-on-success-selected", on(succs));
    set("icon-on-warning-base", on(warnb));
    set("icon-on-warning-hover", on(warns));
    set("icon-on-warning-selected", on(warns));
    set("icon-on-critical-base", on(critb));
    set("icon-on-critical-hover", on(crits));
    set("icon-on-critical-selected", on(crits));
    set("icon-on-info-base", on(infob));
    set("icon-on-info-hover", on(infos));
    set("icon-on-info-selected", on(infos));

    set("icon-diff-add-base", diff_add[10].clone());
    set(
        "icon-diff-add-hover",
        diff_add[if is_dark { 9 } else { 11 }].clone(),
    );
    set(
        "icon-diff-add-active",
        diff_add[if is_dark { 10 } else { 11 }].clone(),
    );
    set("icon-diff-delete-base", diff_delete[9].clone());
    set("icon-diff-delete-hover", diff_delete[10].clone());
    set("icon-diff-modified-base", modified());

    let weak_or_base = if is_dark {
        "var(--text-weak)"
    } else {
        "var(--text-base)"
    };

    if colors.compact {
        set("syntax-comment", "var(--text-weak)".to_owned());
        set("syntax-regexp", "var(--text-base)".to_owned());
        set("syntax-string", content(&colors.success, &success));
        set("syntax-keyword", content(&colors.accent, &accent));
        set("syntax-primitive", content(&colors.primary, &primary));
        set("syntax-operator", weak_or_base.to_owned());
        set("syntax-variable", "var(--text-strong)".to_owned());
        set("syntax-property", content(&colors.info, &info));
        set("syntax-type", content(&colors.warning, &warning));
        set("syntax-constant", content(&colors.accent, &accent));
        set("syntax-punctuation", weak_or_base.to_owned());
        set("syntax-object", "var(--text-strong)".to_owned());
        set("syntax-success", success[10].clone());
        set("syntax-warning", amber[10].clone());
        set("syntax-critical", error[10].clone());
        set("syntax-info", content(&colors.info, &info));
        set("syntax-diff-add", diff_add[10].clone());
        set("syntax-diff-delete", diff_delete[10].clone());
        set("syntax-diff-unknown", "#ff0000".to_owned());

        set("markdown-heading", content(&colors.primary, &primary));
        set("markdown-text", text_base.clone());
        set("markdown-link", content(&colors.interactive, &interactive));
        set("markdown-link-text", content(&colors.info, &info));
        set("markdown-code", content(&colors.success, &success));
        set("markdown-block-quote", content(&colors.warning, &warning));
        set("markdown-emph", content(&colors.warning, &warning));
        set("markdown-strong", content(&colors.accent, &accent));
        set("markdown-horizontal-rule", border_base);
        set(
            "markdown-list-item",
            content(&colors.interactive, &interactive),
        );
        set("markdown-list-enumeration", content(&colors.info, &info));
        set("markdown-image", content(&colors.interactive, &interactive));
        set("markdown-image-text", content(&colors.info, &info));
        set("markdown-code-block", text_base);
    } else {
        set("syntax-comment", "var(--text-weak)".to_owned());
        set("syntax-regexp", "var(--text-base)".to_owned());
        set(
            "syntax-string",
            if is_dark { "#00ceb9" } else { "#006656" }.to_owned(),
        );
        set("syntax-keyword", "var(--text-weak)".to_owned());
        set(
            "syntax-primitive",
            if is_dark { "#ffba92" } else { "#fb4804" }.to_owned(),
        );
        set("syntax-operator", weak_or_base.to_owned());
        set("syntax-variable", "var(--text-strong)".to_owned());
        set(
            "syntax-property",
            if is_dark { "#ff9ae2" } else { "#ed6dc8" }.to_owned(),
        );
        set(
            "syntax-type",
            if is_dark { "#ecf58c" } else { "#596600" }.to_owned(),
        );
        set(
            "syntax-constant",
            if is_dark { "#93e9f6" } else { "#007b80" }.to_owned(),
        );
        set("syntax-punctuation", weak_or_base.to_owned());
        set("syntax-object", "var(--text-strong)".to_owned());
        set("syntax-success", success[10].clone());
        set("syntax-warning", amber[10].clone());
        set("syntax-critical", error[10].clone());
        set(
            "syntax-info",
            if is_dark { "#93e9f6" } else { "#0092a8" }.to_owned(),
        );
        set("syntax-diff-add", diff_add[10].clone());
        set("syntax-diff-delete", diff_delete[10].clone());
        set("syntax-diff-unknown", "#ff0000".to_owned());

        set(
            "markdown-heading",
            if is_dark { "#9d7cd8" } else { "#d68c27" }.to_owned(),
        );
        set(
            "markdown-text",
            if is_dark { "#eeeeee" } else { "#1a1a1a" }.to_owned(),
        );
        set(
            "markdown-link",
            if is_dark { "#fab283" } else { "#3b7dd8" }.to_owned(),
        );
        set(
            "markdown-link-text",
            if is_dark { "#56b6c2" } else { "#318795" }.to_owned(),
        );
        set(
            "markdown-code",
            if is_dark { "#7fd88f" } else { "#3d9a57" }.to_owned(),
        );
        set(
            "markdown-block-quote",
            if is_dark { "#e5c07b" } else { "#b0851f" }.to_owned(),
        );
        set(
            "markdown-emph",
            if is_dark { "#e5c07b" } else { "#b0851f" }.to_owned(),
        );
        set(
            "markdown-strong",
            if is_dark { "#f5a742" } else { "#d68c27" }.to_owned(),
        );
        set(
            "markdown-horizontal-rule",
            if is_dark { "#808080" } else { "#8a8a8a" }.to_owned(),
        );
        set(
            "markdown-list-item",
            if is_dark { "#fab283" } else { "#3b7dd8" }.to_owned(),
        );
        set(
            "markdown-list-enumeration",
            if is_dark { "#56b6c2" } else { "#318795" }.to_owned(),
        );
        set(
            "markdown-image",
            if is_dark { "#fab283" } else { "#3b7dd8" }.to_owned(),
        );
        set(
            "markdown-image-text",
            if is_dark { "#56b6c2" } else { "#318795" }.to_owned(),
        );
        set(
            "markdown-code-block",
            if is_dark { "#eeeeee" } else { "#1a1a1a" }.to_owned(),
        );
    }

    set(
        "avatar-background-pink",
        if is_dark { "#501b3f" } else { "#feeef8" }.to_owned(),
    );
    set(
        "avatar-background-mint",
        if is_dark { "#033a34" } else { "#e1fbf4" }.to_owned(),
    );
    set(
        "avatar-background-orange",
        if is_dark { "#5f2a06" } else { "#fff1e7" }.to_owned(),
    );
    set(
        "avatar-background-purple",
        if is_dark { "#432155" } else { "#f9f1fe" }.to_owned(),
    );
    set(
        "avatar-background-cyan",
        if is_dark { "#0f3058" } else { "#e7f9fb" }.to_owned(),
    );
    set(
        "avatar-background-lime",
        if is_dark { "#2b3711" } else { "#eefadc" }.to_owned(),
    );
    set(
        "avatar-text-pink",
        if is_dark { "#e34ba9" } else { "#cd1d8d" }.to_owned(),
    );
    set(
        "avatar-text-mint",
        if is_dark { "#95f3d9" } else { "#147d6f" }.to_owned(),
    );
    set(
        "avatar-text-orange",
        if is_dark { "#ff802b" } else { "#ed5f00" }.to_owned(),
    );
    set(
        "avatar-text-purple",
        if is_dark { "#9d5bd2" } else { "#8445bc" }.to_owned(),
    );
    set(
        "avatar-text-cyan",
        if is_dark { "#369eff" } else { "#0894b3" }.to_owned(),
    );
    set(
        "avatar-text-lime",
        if is_dark { "#c4f042" } else { "#5d770d" }.to_owned(),
    );

    for (key, value) in overrides {
        tokens.insert(key.clone(), value.clone());
    }

    if colors.compact
        && overrides.contains_key("text-weak")
        && !overrides.contains_key("text-weaker")
    {
        let weak = tokens["text-weak"].clone();
        let next = if weak.starts_with('#') {
            shift(
                &weak,
                ShiftOptions {
                    l: Some(if is_dark { -0.12 } else { 0.12 }),
                    c: Some(0.75),
                    h: None,
                },
            )
        } else {
            weak
        };
        tokens.insert("text-weaker".to_owned(), next);
    }

    if colors.compact {
        if !overrides.contains_key("markdown-text") {
            let base_text = tokens["text-base"].clone();
            tokens.insert("markdown-text".to_owned(), base_text);
        }
        if !overrides.contains_key("markdown-code-block") {
            let base_text = tokens["text-base"].clone();
            tokens.insert("markdown-code-block".to_owned(), base_text);
        }
    }

    if !overrides.contains_key("text-stronger") {
        let strong = tokens["text-strong"].clone();
        tokens.insert("text-stronger".to_owned(), strong);
    }

    Ok(tokens)
}

pub fn resolve_theme(theme: &DesktopTheme) -> Result<ResolvedThemePair> {
    Ok(ResolvedThemePair {
        light: resolve_theme_variant(&theme.light, false)?,
        dark: resolve_theme_variant(&theme.dark, true)?,
    })
}

pub fn theme_to_css(tokens: &ResolvedTheme) -> String {
    tokens
        .iter()
        .map(|(key, value)| format!("--{key}: {value};"))
        .collect::<Vec<_>>()
        .join("\n  ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::types::{ThemePaletteColors, ThemeSeedColors};
    use std::collections::BTreeMap;

    fn sample_palette(dark: bool) -> ThemePaletteColors {
        if dark {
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
        }
    }

    fn sample_seeds() -> ThemeSeedColors {
        ThemeSeedColors {
            neutral: "#1e1e1e".to_owned(),
            primary: "#ff2056".to_owned(),
            success: "#329556".to_owned(),
            warning: "#a47d18".to_owned(),
            error: "#ad163a".to_owned(),
            info: "#4586ca".to_owned(),
            interactive: "#305e8e".to_owned(),
            diff_add: "#329556".to_owned(),
            diff_delete: "#d11a46".to_owned(),
        }
    }

    #[test]
    fn rejects_variant_with_neither_or_both_palette_and_seeds() {
        let empty = ThemeVariant::default();
        assert_eq!(
            resolve_theme_variant(&empty, false).unwrap_err().to_string(),
            "Theme variant requires `palette` or `seeds`"
        );

        let both = ThemeVariant {
            seeds: Some(sample_seeds()),
            palette: Some(sample_palette(false)),
            overrides: None,
            v2_overrides: None,
        };
        assert_eq!(
            resolve_theme_variant(&both, false).unwrap_err().to_string(),
            "Theme variant cannot define both `palette` and `seeds`"
        );
    }

    #[test]
    fn resolves_compact_palette_theme_and_propagates_overrides() {
        let mut overrides = BTreeMap::new();
        overrides.insert("text-base".to_owned(), "#112233".to_owned());
        overrides.insert("text-weak".to_owned(), "#445566".to_owned());
        overrides.insert("background-base".to_owned(), "var(--reddb-color-background)".to_owned());

        let variant = ThemeVariant {
            seeds: None,
            palette: Some(sample_palette(false)),
            overrides: Some(overrides),
            v2_overrides: None,
        };

        let tokens = resolve_theme_variant(&variant, false).unwrap();
        assert_eq!(tokens["background-base"], "var(--reddb-color-background)");
        // Non-hex background override triggers `overlay = true`, so border tones use `rgba(...)`.
        assert!(tokens["border-base"].starts_with("rgba("));
        // Compact override derivation for text-weaker, markdown-text, markdown-code-block, text-stronger
        assert_eq!(tokens["markdown-text"], "#112233");
        assert_eq!(tokens["markdown-code-block"], "#112233");
        assert_eq!(tokens["text-stronger"], tokens["text-strong"]);
        assert!(tokens["text-weaker"].starts_with('#'));
        assert_ne!(tokens["text-weaker"], "#445566");
    }

    #[test]
    fn non_hex_text_weak_override_copies_directly_to_text_weaker() {
        let mut overrides = BTreeMap::new();
        overrides.insert("text-weak".to_owned(), "var(--reddb-color-ink-muted)".to_owned());

        let variant = ThemeVariant {
            seeds: None,
            palette: Some(sample_palette(true)),
            overrides: Some(overrides),
            v2_overrides: None,
        };

        let tokens = resolve_theme_variant(&variant, true).unwrap();
        assert_eq!(tokens["text-weaker"], "var(--reddb-color-ink-muted)");
    }

    #[test]
    fn resolves_seed_based_theme_and_formats_css() {
        let theme = DesktopTheme {
            schema: None,
            name: "Seeded".to_owned(),
            id: "seeded".to_owned(),
            light: ThemeVariant {
                seeds: Some(sample_seeds()),
                palette: None,
                overrides: None,
                v2_overrides: None,
            },
            dark: ThemeVariant {
                seeds: Some(sample_seeds()),
                palette: None,
                overrides: None,
                v2_overrides: None,
            },
        };

        let resolved = resolve_theme(&theme).unwrap();
        assert_eq!(resolved.light["syntax-string"], "#006656");
        assert_eq!(resolved.dark["syntax-string"], "#00ceb9");
        assert_eq!(resolved.light["icon-diff-modified-base"], "#FF8C00");
        assert_eq!(resolved.dark["icon-diff-modified-base"], "#ffba92");
        assert_eq!(resolved.light["avatar-background-pink"], "#feeef8");
        assert_eq!(resolved.dark["avatar-background-pink"], "#501b3f");
        assert_eq!(resolved.light["text-stronger"], resolved.light["text-strong"]);

        let css = theme_to_css(&resolved.dark);
        assert!(css.contains("--syntax-string: #00ceb9;"));
        assert!(css.contains("\n  --"));
    }
}
