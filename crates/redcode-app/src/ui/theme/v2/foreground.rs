//! 1:1 port of `packages/ui/src/theme/v2/foreground.ts`.

use std::collections::BTreeMap;

use anyhow::{Result, bail};

use super::super::color::{ShiftOptions, blend, contrast_ratio, hex_to_oklch, shift};
use super::super::types::{ColorValue, HexColor, V2ColorValue};
use super::mapping::map_v2_semantics;

const GREY_STEPS: [i32; 12] = [
    100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 1100, 1200,
];

fn grey_ref(step: i32) -> V2ColorValue {
    format!("var(--v2-grey-{step})")
}

fn grey_hex(primitives: &BTreeMap<String, V2ColorValue>, step: i32) -> Option<&str> {
    primitives
        .get(&format!("v2-grey-{step}"))
        .map(String::as_str)
        .filter(|hex| hex.starts_with('#'))
}

fn resolve_grey_ref(
    value: &str,
    primitives: &BTreeMap<String, V2ColorValue>,
) -> Result<HexColor> {
    let step_str = value
        .strip_prefix("var(--v2-grey-")
        .and_then(|rest| rest.strip_suffix(')'))
        .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));

    let Some(step_str) = step_str else {
        bail!("Expected grey primitive ref, got {value}");
    };
    let step: i32 = step_str.parse()?;
    let Some(hex) = grey_hex(primitives, step) else {
        bail!("Missing grey primitive v2-grey-{step_str}");
    };

    Ok(hex.to_owned())
}

fn pick_grey(
    primitives: &BTreeMap<String, V2ColorValue>,
    background: &str,
    min_contrast: f64,
    target: i32,
) -> i32 {
    let matches: Vec<i32> = GREY_STEPS
        .iter()
        .copied()
        .filter(|&step| {
            grey_hex(primitives, step)
                .is_some_and(|hex| contrast_ratio(hex, background) >= min_contrast)
        })
        .collect();

    if matches.is_empty() {
        return target;
    }

    matches.into_iter().reduce(|best, step| {
        if (step - target).abs() < (best - target).abs() {
            step
        } else {
            best
        }
    }).unwrap_or(target)
}

pub fn map_v2_foreground(
    ink: &str,
    is_dark: bool,
    primitives: &BTreeMap<String, V2ColorValue>,
    overrides: Option<&BTreeMap<String, ColorValue>>,
) -> Result<BTreeMap<String, V2ColorValue>> {
    let tint = hex_to_oklch(ink);

    let body = shift(
        ink,
        ShiftOptions {
            l: Some(if is_dark {
                (0.88 - tint.l).max(0.0) * 0.4
            } else {
                -(tint.l - 0.18).max(0.0) * 0.24
            }),
            c: Some(if is_dark { 1.04 } else { 1.02 }),
            h: None,
        },
    );

    let semantics = map_v2_semantics(is_dark);
    let bg_base = resolve_grey_ref(
        semantics
            .get("v2-background-bg-base")
            .map(String::as_str)
            .unwrap_or(""),
        primitives,
    )?;
    let bg_contrast = resolve_grey_ref(
        semantics
            .get("v2-background-bg-contrast")
            .map(String::as_str)
            .unwrap_or(""),
        primitives,
    )?;
    let bg_inverse = resolve_grey_ref(
        semantics
            .get("v2-background-bg-inverse")
            .map(String::as_str)
            .unwrap_or(""),
        primitives,
    )?;

    let inverse_target = if hex_to_oklch(&bg_inverse).l > 0.55 {
        1100
    } else if grey_hex(primitives, 50).is_some() {
        50
    } else {
        100
    };

    let text_base = if is_dark {
        blend("#ffffff", &body, 0.9)
    } else {
        shift(
            &body,
            ShiftOptions {
                l: Some(-0.07),
                c: Some(1.04),
                h: None,
            },
        )
    };

    let text_muted = overrides
        .and_then(|o| o.get("text-weak").cloned())
        .unwrap_or_else(|| {
            shift(
                &body,
                ShiftOptions {
                    l: Some(if is_dark { -0.11 } else { 0.11 }),
                    c: Some(0.9),
                    h: None,
                },
            )
        });

    let text_faint = shift(
        &body,
        ShiftOptions {
            l: Some(if is_dark { -0.2 } else { 0.21 }),
            c: Some(if is_dark { 0.78 } else { 0.72 }),
            h: None,
        },
    );

    let mut out = BTreeMap::new();
    out.insert("v2-text-text-base".to_owned(), text_base);
    out.insert("v2-text-text-muted".to_owned(), text_muted);
    out.insert("v2-text-text-faint".to_owned(), text_faint);
    out.insert(
        "v2-icon-icon-base".to_owned(),
        grey_ref(pick_grey(
            primitives,
            &bg_base,
            7.0,
            if is_dark { 400 } else { 800 },
        )),
    );
    out.insert(
        "v2-icon-icon-muted".to_owned(),
        grey_ref(pick_grey(primitives, &bg_base, 3.0, 600)),
    );
    out.insert(
        "v2-icon-icon-faint".to_owned(),
        grey_ref(pick_grey(primitives, &bg_base, 1.5, 500)),
    );
    out.insert(
        "v2-icon-icon-inverse".to_owned(),
        grey_ref(pick_grey(primitives, &bg_inverse, 7.0, inverse_target)),
    );
    out.insert(
        "v2-icon-icon-contrast".to_owned(),
        grey_ref(pick_grey(primitives, &bg_contrast, 7.0, 100)),
    );
    out.insert(
        "v2-icon-icon-accent".to_owned(),
        if is_dark {
            "var(--v2-blue-400)".to_owned()
        } else {
            "var(--v2-blue-600)".to_owned()
        },
    );
    out.insert(
        "v2-icon-icon-accent-hover".to_owned(),
        if is_dark {
            "var(--v2-blue-300)".to_owned()
        } else {
            "var(--v2-blue-700)".to_owned()
        },
    );
    Ok(out)
}
