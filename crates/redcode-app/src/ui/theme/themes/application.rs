//! 1:1 port of `packages/ui/src/theme/themes/application.ts`.
//!
//! The built-in Redcode theme: the reddb.io Design System's Application Theme.
//!
//! Every color below is a role from the vendored design system (`--reddb-color-*`), resolved per
//! Color Scheme by `@reddb-io/design-system`. Nothing here is a raw color except the seeds, which
//! only feed the engine's derived scales (diff, syntax, markdown) that the design system has no
//! role for; they are the design system's Brand stops at the pinned release. Both variants share
//! one set of references because the roles flip with `data-color-scheme`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::ui::theme::types::{
    ColorValue, DesktopTheme, ThemePaletteColors, ThemeVariant, V2ColorValue,
};

pub const APPLICATION_THEME_ID: &str = "application";

fn role(name: &str) -> String {
    format!("var(--reddb-color-{name})")
}

fn mix(a: &str, percent: u32, b: &str) -> String {
    format!("color-mix(in srgb, {a} {percent}%, {b})")
}

fn mix_transparent(a: &str, percent: u32) -> String {
    mix(a, percent, "transparent")
}

fn ink(percent: u32, over: &str) -> String {
    mix(&role("foreground"), percent, over)
}

fn ink_transparent(percent: u32) -> String {
    ink(percent, "transparent")
}

fn feedback(tone: &str, part: &str) -> String {
    role(&format!("feedback-{tone}-{part}"))
}

fn palette(dark: bool) -> ThemePaletteColors {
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

struct DesignSystemCodeColors {
    syntax_comment: &'static str,
    syntax_keyword: &'static str,
    syntax_string: &'static str,
    syntax_number: &'static str,
    syntax_variable: &'static str,
    syntax_type: &'static str,
    syntax_constant: &'static str,
    syntax_operator: &'static str,
    syntax_punctuation: &'static str,
    feedback_danger_foreground: &'static str,
    feedback_success_foreground: &'static str,
    feedback_warning_foreground: &'static str,
    feedback_info_foreground: &'static str,
    diff_addition_surface: &'static str,
    diff_addition_foreground: &'static str,
    diff_addition_border: &'static str,
    diff_deletion_surface: &'static str,
    diff_deletion_foreground: &'static str,
    diff_deletion_border: &'static str,
    diff_modification_foreground: &'static str,
    markdown_heading: &'static str,
    markdown_body: &'static str,
    markdown_link: &'static str,
    markdown_code: &'static str,
    markdown_quote: &'static str,
    markdown_quote_border: &'static str,
    markdown_list_marker: &'static str,
}

/// Vendored `@reddb-io/design-system/color` (`light.json`).
const LIGHT_CODE_COLORS: DesignSystemCodeColors = DesignSystemCodeColors {
    syntax_comment: "#4a5162",
    syntax_keyword: "#07080a",
    syntax_string: "#23683c",
    syntax_number: "#735811",
    syntax_variable: "#1e222d",
    syntax_type: "#4a5162",
    syntax_constant: "#735811",
    syntax_operator: "#07080a",
    syntax_punctuation: "#333949",
    feedback_danger_foreground: "#ad163a",
    feedback_success_foreground: "#23683c",
    feedback_warning_foreground: "#735811",
    feedback_info_foreground: "#305e8e",
    diff_addition_surface: "#d8f9e0",
    diff_addition_foreground: "#23683c",
    diff_addition_border: "#329556",
    diff_deletion_surface: "#feeaea",
    diff_deletion_foreground: "#ad163a",
    diff_deletion_border: "#d11a46",
    diff_modification_foreground: "#735811",
    markdown_heading: "#07080a",
    markdown_body: "#07080a",
    markdown_link: "#07080a",
    markdown_code: "#07080a",
    markdown_quote: "#4a5162",
    markdown_quote_border: "#d3d6de",
    markdown_list_marker: "#4a5162",
};

/// Vendored `@reddb-io/design-system/color` (`dark.json`).
const DARK_CODE_COLORS: DesignSystemCodeColors = DesignSystemCodeColors {
    syntax_comment: "#8b91a1",
    syntax_keyword: "#f4f5f7",
    syntax_string: "#4ade80",
    syntax_number: "#fbbf24",
    syntax_variable: "#e7e9ee",
    syntax_type: "#b3b8c4",
    syntax_constant: "#fbbf24",
    syntax_operator: "#f4f5f7",
    syntax_punctuation: "#8b91a1",
    feedback_danger_foreground: "#ff7899",
    feedback_success_foreground: "#4ade80",
    feedback_warning_foreground: "#fbbf24",
    feedback_info_foreground: "#57a9ff",
    diff_addition_surface: "#0a2f17",
    diff_addition_foreground: "#4ade80",
    diff_addition_border: "#4ade80",
    diff_deletion_surface: "#3f191c",
    diff_deletion_foreground: "#ff7899",
    diff_deletion_border: "#ff6389",
    diff_modification_foreground: "#fbbf24",
    markdown_heading: "#f4f5f7",
    markdown_body: "#f4f5f7",
    markdown_link: "#f4f5f7",
    markdown_code: "#f4f5f7",
    markdown_quote: "#b3b8c4",
    markdown_quote_border: "#333949",
    markdown_list_marker: "#b3b8c4",
};

fn insert_ramp(
    out: &mut BTreeMap<String, V2ColorValue>,
    name: &str,
    light: &str,
    dark: &str,
    mid: &str,
) {
    let white = role("neutral-0");
    let black = role("neutral-950");
    let steps: [(u16, String); 12] = [
        (100, mix(light, 14, &white)),
        (200, mix(light, 26, &white)),
        (300, mix(light, 44, &white)),
        (400, dark.to_owned()),
        (500, mix(dark, 50, mid)),
        (600, mid.to_owned()),
        (700, mix(mid, 84, &black)),
        (800, mix(mid, 68, &black)),
        (900, mix(mid, 52, &black)),
        (1000, mix(mid, 38, &black)),
        (1100, mix(mid, 26, &black)),
        (1200, mix(mid, 16, &black)),
    ];
    for (step, value) in steps {
        out.insert(format!("v2-{name}-{step}"), value);
    }
}

fn insert_ramps(out: &mut BTreeMap<String, V2ColorValue>) {
    out.insert("v2-grey-50".to_owned(), role("neutral-0"));
    out.insert("v2-grey-100".to_owned(), role("neutral-50"));
    out.insert("v2-grey-200".to_owned(), role("neutral-100"));
    out.insert(
        "v2-grey-300".to_owned(),
        mix(&role("neutral-100"), 50, &role("neutral-200")),
    );
    out.insert("v2-grey-400".to_owned(), role("neutral-200"));
    out.insert("v2-grey-500".to_owned(), role("neutral-300"));
    out.insert("v2-grey-600".to_owned(), role("neutral-400"));
    out.insert("v2-grey-700".to_owned(), role("neutral-500"));
    out.insert("v2-grey-800".to_owned(), role("neutral-600"));
    out.insert("v2-grey-900".to_owned(), role("neutral-700"));
    out.insert("v2-grey-1000".to_owned(), role("neutral-800"));
    out.insert("v2-grey-1100".to_owned(), role("neutral-900"));
    out.insert("v2-grey-1200".to_owned(), role("neutral-950"));

    insert_ramp(out, "red", &role("red-100"), &role("red-400"), &role("red-600"));
    insert_ramp(
        out,
        "orange",
        &role("amber-100"),
        &role("orange-400"),
        &role("orange-600"),
    );
    insert_ramp(
        out,
        "yellow",
        &role("amber-100"),
        &role("amber-400"),
        &role("amber-600"),
    );
    insert_ramp(
        out,
        "green",
        &role("green-100"),
        &role("green-400"),
        &role("green-600"),
    );
    insert_ramp(
        out,
        "cyan",
        &role("blue-100"),
        &role("teal-400"),
        &role("teal-600"),
    );
    insert_ramp(
        out,
        "blue",
        &role("blue-100"),
        &role("azure-400"),
        &role("azure-600"),
    );
    insert_ramp(
        out,
        "purple",
        &role("blue-100"),
        &role("violet-400"),
        &role("violet-600"),
    );
    insert_ramp(
        out,
        "pink",
        &role("red-100"),
        &role("magenta-400"),
        &role("magenta-600"),
    );
}

fn semantics(dark: bool) -> BTreeMap<String, V2ColorValue> {
    let foreground = role("foreground");
    let background = role("background");
    let muted = role("ink-muted");
    let base = role("elevation-base-surface");
    let raised = role("elevation-raised-surface");
    let sunken = role("elevation-sunken-surface");

    let mut out = BTreeMap::new();
    insert_ramps(&mut out);

    // Layered fills: the design system has no ladder of greys, so a layer is Ink over the surface it sits on.
    out.insert(
        "v2-background-bg-layer-01".to_owned(),
        ink(if dark { 8 } else { 5 }, &base),
    );
    out.insert(
        "v2-background-bg-layer-02".to_owned(),
        ink(if dark { 12 } else { 9 }, &base),
    );
    out.insert(
        "v2-background-bg-layer-03".to_owned(),
        ink(if dark { 20 } else { 18 }, &base),
    );
    out.insert(
        "v2-background-bg-layer-04".to_owned(),
        ink(if dark { 32 } else { 30 }, &base),
    );

    out.insert("v2-background-bg-deep".to_owned(), sunken.clone());
    out.insert("v2-background-bg-base".to_owned(), base.clone());
    out.insert("v2-background-bg-inverse".to_owned(), foreground.clone());
    out.insert(
        "v2-background-bg-contrast".to_owned(),
        ink(if dark { 78 } else { 90 }, &background),
    );
    out.insert(
        "v2-background-bg-icon-button-contrast".to_owned(),
        ink(if dark { 78 } else { 90 }, &background),
    );
    out.insert(
        "v2-background-bg-button-neutral".to_owned(),
        if dark { ink_transparent(6) } else { raised },
    );
    out.insert("v2-background-bg-accent".to_owned(), role("primary"));
    out.insert(
        "v2-background-bg-code-path".to_owned(),
        feedback("info", "surface"),
    );

    out.insert("v2-text-text-base".to_owned(), foreground.clone());
    out.insert("v2-text-text-muted".to_owned(), muted.clone());
    // Secondary text stays on `ink-muted`: the design system has no weaker ink that holds AA.
    out.insert("v2-text-text-faint".to_owned(), muted.clone());
    out.insert("v2-text-text-inverse".to_owned(), background.clone());
    out.insert("v2-text-text-contrast".to_owned(), background.clone());
    // Accent copy is ink and links are ink with an underline; red means the primary action or an error.
    out.insert("v2-text-text-accent".to_owned(), role("primary-text"));
    out.insert("v2-text-text-accent-hover".to_owned(), foreground.clone());
    out.insert(
        "v2-text-text-code-accent".to_owned(),
        feedback("info", "foreground"),
    );
    out.insert(
        "v2-text-text-code-path".to_owned(),
        feedback("info", "foreground"),
    );

    out.insert("v2-icon-icon-base".to_owned(), muted.clone());
    out.insert("v2-icon-icon-muted".to_owned(), mix(&muted, 72, &background));
    out.insert("v2-icon-icon-faint".to_owned(), mix(&muted, 52, &background));
    out.insert("v2-icon-icon-inverse".to_owned(), background.clone());
    out.insert("v2-icon-icon-contrast".to_owned(), background.clone());
    out.insert("v2-icon-icon-accent".to_owned(), foreground.clone());
    out.insert("v2-icon-icon-accent-hover".to_owned(), foreground.clone());

    out.insert("v2-border-border-muted".to_owned(), role("muted"));
    out.insert(
        "v2-border-border-base".to_owned(),
        role("elevation-base-border"),
    );
    out.insert("v2-border-border-strong".to_owned(), role("control-edge"));
    out.insert("v2-border-border-inverse".to_owned(), foreground.clone());
    out.insert("v2-border-border-focus".to_owned(), role("focus"));

    // Quiet-control states, per the design system: hover 8%, pressed 12% of the ink.
    out.insert(
        "v2-overlay-simple-overlay-hover".to_owned(),
        ink_transparent(8),
    );
    out.insert(
        "v2-overlay-simple-overlay-pressed".to_owned(),
        ink_transparent(12),
    );
    out.insert(
        "v2-overlay-simple-overlay-contrast-hover".to_owned(),
        mix_transparent(&background, 14),
    );
    out.insert(
        "v2-overlay-simple-overlay-contrast-pressed".to_owned(),
        mix_transparent(&background, 24),
    );
    out.insert(
        "v2-overlay-simple-overlay-scrim".to_owned(),
        mix_transparent(&role("scrim"), if dark { 60 } else { 40 }),
    );
    out.insert(
        "v2-overlay-gradient-depth-overlay-depth-top".to_owned(),
        background.clone(),
    );
    out.insert(
        "v2-overlay-gradient-depth-overlay-depth-bot".to_owned(),
        mix_transparent(&background, 0),
    );
    out.insert(
        "v2-overlay-simple-tab-active-scrim".to_owned(),
        mix_transparent(&base, 0),
    );
    out.insert(
        "v2-overlay-simple-tab-hover-scrim".to_owned(),
        mix_transparent(&base, 0),
    );
    out.insert(
        "v2-overlay-simple-tab-scrim".to_owned(),
        mix_transparent(&sunken, 0),
    );

    out.insert("v2-state-bg-success".to_owned(), feedback("success", "surface"));
    out.insert(
        "v2-state-fg-success".to_owned(),
        feedback("success", "foreground"),
    );
    out.insert(
        "v2-state-border-success".to_owned(),
        feedback("success", "border"),
    );
    out.insert("v2-state-bg-warning".to_owned(), feedback("warning", "surface"));
    out.insert(
        "v2-state-fg-warning".to_owned(),
        feedback("warning", "foreground"),
    );
    out.insert(
        "v2-state-border-warning".to_owned(),
        feedback("warning", "border"),
    );
    out.insert("v2-state-bg-danger".to_owned(), feedback("danger", "surface"));
    out.insert(
        "v2-state-fg-danger".to_owned(),
        feedback("danger", "foreground"),
    );
    out.insert(
        "v2-state-border-danger".to_owned(),
        feedback("danger", "border"),
    );
    out.insert("v2-state-bg-info".to_owned(), feedback("info", "surface"));
    out.insert("v2-state-fg-info".to_owned(), feedback("info", "foreground"));
    out.insert("v2-state-border-info".to_owned(), feedback("info", "border"));

    // Session status marks. Waiting on the user is amber and live work is the running-badge blue;
    // red is kept for a failed turn, and an unseen finish is plain ink.
    out.insert(
        "v2-status-attention".to_owned(),
        feedback("warning", "foreground"),
    );
    out.insert("v2-status-working".to_owned(), feedback("info", "foreground"));
    out.insert("v2-status-queued".to_owned(), muted);
    out.insert(
        "v2-status-failed".to_owned(),
        feedback("danger", "foreground"),
    );
    out.insert("v2-status-done".to_owned(), foreground);

    // Categorical identities, never the order of a list: build is the Brand red, the rest are the Series roles.
    for (name, color) in [
        ("build", role("primary")),
        ("plan", role("series-5")),
        ("explore", role("series-1")),
        ("review", feedback("success", "foreground")),
        ("writer", role("series-4")),
    ] {
        out.insert(format!("v2-agent-{name}-solid"), color.clone());
        out.insert(
            format!("v2-agent-{name}-border"),
            mix_transparent(&color, 24),
        );
        out.insert(
            format!("v2-agent-{name}-background"),
            mix_transparent(&color, 8),
        );
    }

    out.insert(
        "v2-elevation-raised".to_owned(),
        "var(--reddb-shadow-elevation-raised)".to_owned(),
    );
    out.insert(
        "v2-elevation-floating".to_owned(),
        "var(--reddb-shadow-elevation-overlay)".to_owned(),
    );
    out.insert(
        "v2-elevation-overlay".to_owned(),
        "var(--reddb-shadow-elevation-overlay)".to_owned(),
    );
    out.insert(
        "v2-elevation-button-neutral".to_owned(),
        format!("0 0 0 1px {}", role("control-edge")),
    );
    out.insert("v2-elevation-button-contrast".to_owned(), "none".to_owned());
    out.insert("v2-elevation-elements".to_owned(), "none".to_owned());
    out.insert(
        "v2-elevation-switch-off".to_owned(),
        format!("inset 0 0 0 1px {}", role("control-edge")),
    );
    out.insert("v2-elevation-switch-on".to_owned(), "none".to_owned());

    out.insert(
        "v2-illustration-illustration-layer-01".to_owned(),
        ink(if dark { 10 } else { 6 }, &base),
    );
    out.insert(
        "v2-illustration-illustration-layer-02".to_owned(),
        ink(if dark { 16 } else { 11 }, &base),
    );
    out.insert(
        "v2-illustration-illustration-layer-03".to_owned(),
        ink(if dark { 26 } else { 20 }, &base),
    );

    out
}

/// The legacy (non-v2) tokens the existing components still read. Unlisted ones stay engine-derived.
fn legacy(dark: bool) -> BTreeMap<String, ColorValue> {
    let code = if dark {
        &DARK_CODE_COLORS
    } else {
        &LIGHT_CODE_COLORS
    };
    let foreground = role("foreground");
    let background = role("background");
    let muted = role("ink-muted");
    let raised = role("elevation-raised-surface");
    let overlay = role("elevation-overlay-surface");
    let sunken = role("elevation-sunken-surface");
    let disabled = ink_transparent(38);
    let hover = ink_transparent(8);
    let pressed = ink_transparent(12);

    let mut out = BTreeMap::new();

    out.insert("background-base".to_owned(), background.clone());
    out.insert("background-weak".to_owned(), sunken);
    out.insert("background-strong".to_owned(), ink(4, &background));
    out.insert("background-stronger".to_owned(), ink(8, &background));

    out.insert("surface-base".to_owned(), ink_transparent(4));
    out.insert("surface-base-hover".to_owned(), hover.clone());
    out.insert("surface-base-active".to_owned(), pressed.clone());
    out.insert("surface-base-interactive-active".to_owned(), ink_transparent(10));
    out.insert("surface-inset-base".to_owned(), ink_transparent(4));
    out.insert("surface-inset-base-hover".to_owned(), hover.clone());
    out.insert("surface-inset-strong".to_owned(), ink_transparent(8));
    out.insert("surface-inset-strong-hover".to_owned(), pressed.clone());
    out.insert("surface-raised-base".to_owned(), raised.clone());
    out.insert("surface-raised-base-hover".to_owned(), ink(6, &raised));
    out.insert("surface-raised-base-active".to_owned(), ink(10, &raised));
    out.insert("surface-raised-strong".to_owned(), raised.clone());
    out.insert("surface-raised-strong-hover".to_owned(), ink(6, &raised));
    out.insert("surface-raised-stronger".to_owned(), overlay.clone());
    out.insert("surface-raised-stronger-hover".to_owned(), ink(6, &overlay));
    out.insert("surface-raised-stronger-non-alpha".to_owned(), overlay.clone());
    out.insert("surface-float-base".to_owned(), overlay.clone());
    out.insert("surface-float-base-hover".to_owned(), ink(6, &overlay));
    out.insert("surface-weak".to_owned(), ink_transparent(4));
    out.insert("surface-weaker".to_owned(), ink_transparent(2));
    out.insert("surface-strong".to_owned(), ink_transparent(10));
    out.insert("surface-brand-base".to_owned(), role("primary"));
    out.insert("surface-brand-hover".to_owned(), role("primary-active"));
    out.insert("surface-interactive-base".to_owned(), ink_transparent(10));
    out.insert("surface-interactive-hover".to_owned(), ink_transparent(14));
    out.insert("surface-interactive-weak".to_owned(), ink_transparent(6));
    out.insert("surface-interactive-weak-hover".to_owned(), ink_transparent(10));
    out.insert("surface-success-base".to_owned(), feedback("success", "surface"));
    out.insert(
        "surface-success-weak".to_owned(),
        mix_transparent(&feedback("success", "surface"), 60),
    );
    out.insert("surface-success-strong".to_owned(), feedback("success", "fill"));
    out.insert("surface-warning-base".to_owned(), feedback("warning", "surface"));
    out.insert(
        "surface-warning-weak".to_owned(),
        mix_transparent(&feedback("warning", "surface"), 60),
    );
    out.insert("surface-warning-strong".to_owned(), feedback("warning", "fill"));
    out.insert("surface-critical-base".to_owned(), feedback("danger", "surface"));
    out.insert(
        "surface-critical-weak".to_owned(),
        mix_transparent(&feedback("danger", "surface"), 60),
    );
    out.insert("surface-critical-strong".to_owned(), feedback("danger", "fill"));
    out.insert("surface-info-base".to_owned(), feedback("info", "surface"));
    out.insert(
        "surface-info-weak".to_owned(),
        mix_transparent(&feedback("info", "surface"), 60),
    );
    out.insert("surface-info-strong".to_owned(), feedback("info", "fill"));

    out.insert("input-base".to_owned(), background.clone());
    out.insert("input-hover".to_owned(), ink(4, &background));
    out.insert("input-active".to_owned(), ink(8, &background));
    out.insert("input-selected".to_owned(), ink(8, &background));
    out.insert("input-focus".to_owned(), background.clone());
    out.insert("input-disabled".to_owned(), ink(4, &background));

    out.insert("text-strong".to_owned(), foreground.clone());
    out.insert("text-base".to_owned(), muted.clone());
    out.insert("text-weak".to_owned(), muted.clone());
    out.insert("text-weaker".to_owned(), disabled.clone());
    out.insert("text-invert-base".to_owned(), background.clone());
    out.insert("text-invert-weak".to_owned(), mix_transparent(&background, 72));
    out.insert("text-invert-weaker".to_owned(), mix_transparent(&background, 48));
    out.insert("text-invert-strong".to_owned(), background.clone());
    out.insert("text-interactive-base".to_owned(), foreground.clone());
    out.insert("text-on-brand-base".to_owned(), role("on-primary"));
    out.insert(
        "text-on-brand-weak".to_owned(),
        mix_transparent(&role("on-primary"), 72),
    );
    out.insert(
        "text-on-brand-weaker".to_owned(),
        mix_transparent(&role("on-primary"), 52),
    );
    out.insert("text-on-brand-strong".to_owned(), role("on-primary"));
    out.insert("text-on-interactive-base".to_owned(), background.clone());
    out.insert(
        "text-on-interactive-weak".to_owned(),
        mix_transparent(&background, 72),
    );
    out.insert("text-on-success-base".to_owned(), feedback("success", "foreground"));
    out.insert("text-on-success-weak".to_owned(), feedback("success", "foreground"));
    out.insert("text-on-success-strong".to_owned(), feedback("success", "foreground"));
    out.insert("text-on-warning-base".to_owned(), feedback("warning", "foreground"));
    out.insert("text-on-warning-weak".to_owned(), feedback("warning", "foreground"));
    out.insert("text-on-warning-strong".to_owned(), feedback("warning", "foreground"));
    out.insert("text-on-critical-base".to_owned(), feedback("danger", "foreground"));
    out.insert("text-on-critical-weak".to_owned(), feedback("danger", "foreground"));
    out.insert("text-on-critical-strong".to_owned(), feedback("danger", "foreground"));
    out.insert("text-on-info-base".to_owned(), feedback("info", "foreground"));
    out.insert("text-on-info-weak".to_owned(), feedback("info", "foreground"));
    out.insert("text-on-info-strong".to_owned(), feedback("info", "foreground"));
    out.insert("text-diff-add-base".to_owned(), feedback("success", "foreground"));
    out.insert("text-diff-add-strong".to_owned(), feedback("success", "foreground"));
    out.insert("text-diff-delete-base".to_owned(), feedback("danger", "foreground"));
    out.insert("text-diff-delete-strong".to_owned(), feedback("danger", "foreground"));

    out.insert("button-primary-base".to_owned(), role("primary"));
    out.insert("button-secondary-base".to_owned(), ink_transparent(6));
    out.insert("button-secondary-hover".to_owned(), ink_transparent(10));
    out.insert("button-ghost-hover".to_owned(), hover);
    out.insert("button-ghost-hover2".to_owned(), pressed);

    out.insert("border-base".to_owned(), role("elevation-base-border"));
    out.insert("border-hover".to_owned(), role("control-edge"));
    out.insert("border-active".to_owned(), foreground.clone());
    out.insert("border-selected".to_owned(), foreground.clone());
    out.insert("border-disabled".to_owned(), role("muted"));
    out.insert("border-focus".to_owned(), role("focus"));
    out.insert("border-color".to_owned(), role("elevation-base-border"));
    out.insert("border-weak-base".to_owned(), role("muted"));
    out.insert("border-weak-hover".to_owned(), role("elevation-base-border"));
    out.insert("border-weak-active".to_owned(), role("control-edge"));
    out.insert("border-weak-selected".to_owned(), foreground.clone());
    out.insert("border-weak-disabled".to_owned(), ink_transparent(4));
    out.insert("border-weak-focus".to_owned(), role("focus"));
    out.insert("border-weaker-base".to_owned(), ink_transparent(5));
    out.insert("border-weaker-hover".to_owned(), role("muted"));
    out.insert("border-weaker-active".to_owned(), role("elevation-base-border"));
    out.insert("border-weaker-selected".to_owned(), foreground.clone());
    out.insert("border-weaker-disabled".to_owned(), ink_transparent(3));
    out.insert("border-weaker-focus".to_owned(), role("focus"));
    out.insert("border-strong-base".to_owned(), role("control-edge"));
    out.insert("border-strong-hover".to_owned(), foreground.clone());
    out.insert("border-strong-active".to_owned(), foreground.clone());
    out.insert("border-strong-selected".to_owned(), foreground.clone());
    out.insert("border-strong-disabled".to_owned(), role("muted"));
    out.insert("border-strong-focus".to_owned(), role("focus"));
    out.insert("border-interactive-base".to_owned(), foreground.clone());
    out.insert("border-interactive-hover".to_owned(), foreground.clone());
    out.insert("border-interactive-active".to_owned(), foreground.clone());
    out.insert("border-interactive-selected".to_owned(), foreground.clone());
    out.insert("border-interactive-disabled".to_owned(), role("muted"));
    out.insert("border-interactive-focus".to_owned(), role("focus"));
    out.insert("border-success-base".to_owned(), feedback("success", "border"));
    out.insert("border-success-hover".to_owned(), feedback("success", "foreground"));
    out.insert("border-success-selected".to_owned(), feedback("success", "foreground"));
    out.insert("border-warning-base".to_owned(), feedback("warning", "border"));
    out.insert("border-warning-hover".to_owned(), feedback("warning", "foreground"));
    out.insert("border-warning-selected".to_owned(), feedback("warning", "foreground"));
    out.insert("border-critical-base".to_owned(), feedback("danger", "border"));
    out.insert("border-critical-hover".to_owned(), feedback("danger", "foreground"));
    out.insert("border-critical-selected".to_owned(), feedback("danger", "foreground"));
    out.insert("border-info-base".to_owned(), feedback("info", "border"));
    out.insert("border-info-hover".to_owned(), feedback("info", "foreground"));
    out.insert("border-info-selected".to_owned(), feedback("info", "foreground"));

    out.insert("icon-base".to_owned(), muted.clone());
    out.insert("icon-hover".to_owned(), foreground.clone());
    out.insert("icon-active".to_owned(), foreground.clone());
    out.insert("icon-selected".to_owned(), foreground.clone());
    out.insert("icon-disabled".to_owned(), disabled.clone());
    out.insert("icon-focus".to_owned(), role("focus"));
    out.insert("icon-invert-base".to_owned(), background.clone());
    out.insert("icon-weak-base".to_owned(), mix(&muted, 72, &background));
    out.insert("icon-weak-hover".to_owned(), muted);
    out.insert("icon-weak-active".to_owned(), foreground.clone());
    out.insert("icon-weak-selected".to_owned(), foreground.clone());
    out.insert("icon-weak-disabled".to_owned(), disabled.clone());
    out.insert("icon-weak-focus".to_owned(), role("focus"));
    out.insert("icon-strong-base".to_owned(), foreground.clone());
    out.insert("icon-strong-hover".to_owned(), foreground.clone());
    out.insert("icon-strong-active".to_owned(), foreground.clone());
    out.insert("icon-strong-selected".to_owned(), foreground.clone());
    out.insert("icon-strong-disabled".to_owned(), disabled);
    out.insert("icon-strong-focus".to_owned(), role("focus"));
    out.insert("icon-brand-base".to_owned(), role("primary"));
    out.insert("icon-interactive-base".to_owned(), foreground);
    out.insert("icon-success-base".to_owned(), feedback("success", "foreground"));
    out.insert("icon-success-hover".to_owned(), feedback("success", "foreground"));
    out.insert("icon-success-active".to_owned(), feedback("success", "foreground"));
    out.insert("icon-warning-base".to_owned(), feedback("warning", "foreground"));
    out.insert("icon-warning-hover".to_owned(), feedback("warning", "foreground"));
    out.insert("icon-warning-active".to_owned(), feedback("warning", "foreground"));
    out.insert("icon-critical-base".to_owned(), feedback("danger", "foreground"));
    out.insert("icon-critical-hover".to_owned(), feedback("danger", "foreground"));
    out.insert("icon-critical-active".to_owned(), feedback("danger", "foreground"));
    out.insert("icon-info-base".to_owned(), feedback("info", "foreground"));
    out.insert("icon-info-hover".to_owned(), feedback("info", "foreground"));
    out.insert("icon-info-active".to_owned(), feedback("info", "foreground"));
    out.insert("icon-on-brand-base".to_owned(), role("on-primary"));
    out.insert("icon-on-brand-hover".to_owned(), role("on-primary"));
    out.insert("icon-on-brand-selected".to_owned(), role("on-primary"));
    out.insert("icon-agent-build-base".to_owned(), role("primary"));
    out.insert("icon-agent-plan-base".to_owned(), role("series-5"));
    out.insert("icon-agent-docs-base".to_owned(), role("series-4"));
    out.insert("icon-agent-ask-base".to_owned(), role("series-1"));

    // Syntax and Markdown come from the design system's Color Layer, the contract it publishes for redcode.
    out.insert("syntax-comment".to_owned(), code.syntax_comment.to_owned());
    out.insert("syntax-keyword".to_owned(), code.syntax_keyword.to_owned());
    out.insert("syntax-string".to_owned(), code.syntax_string.to_owned());
    out.insert("syntax-primitive".to_owned(), code.syntax_number.to_owned());
    out.insert("syntax-property".to_owned(), code.syntax_variable.to_owned());
    out.insert("syntax-type".to_owned(), code.syntax_type.to_owned());
    out.insert("syntax-constant".to_owned(), code.syntax_constant.to_owned());
    out.insert("syntax-operator".to_owned(), code.syntax_operator.to_owned());
    out.insert(
        "syntax-punctuation".to_owned(),
        code.syntax_punctuation.to_owned(),
    );
    out.insert("syntax-variable".to_owned(), code.syntax_variable.to_owned());
    out.insert("syntax-object".to_owned(), code.syntax_variable.to_owned());
    out.insert("syntax-regexp".to_owned(), code.syntax_string.to_owned());
    out.insert(
        "syntax-critical".to_owned(),
        code.feedback_danger_foreground.to_owned(),
    );
    out.insert(
        "syntax-success".to_owned(),
        code.feedback_success_foreground.to_owned(),
    );
    out.insert(
        "syntax-warning".to_owned(),
        code.feedback_warning_foreground.to_owned(),
    );
    out.insert("syntax-info".to_owned(), code.feedback_info_foreground.to_owned());
    out.insert(
        "syntax-diff-add".to_owned(),
        code.diff_addition_foreground.to_owned(),
    );
    out.insert(
        "syntax-diff-delete".to_owned(),
        code.diff_deletion_foreground.to_owned(),
    );
    out.insert(
        "syntax-diff-unknown".to_owned(),
        code.diff_modification_foreground.to_owned(),
    );
    out.insert(
        "markdown-heading".to_owned(),
        code.markdown_heading.to_owned(),
    );
    out.insert("markdown-text".to_owned(), code.markdown_body.to_owned());
    out.insert("markdown-link".to_owned(), code.markdown_link.to_owned());
    out.insert("markdown-link-text".to_owned(), code.markdown_link.to_owned());
    out.insert("markdown-code".to_owned(), code.markdown_code.to_owned());
    out.insert(
        "markdown-block-quote".to_owned(),
        code.markdown_quote.to_owned(),
    );
    out.insert("markdown-emph".to_owned(), code.markdown_body.to_owned());
    out.insert("markdown-strong".to_owned(), code.markdown_heading.to_owned());
    out.insert(
        "markdown-horizontal-rule".to_owned(),
        code.markdown_quote_border.to_owned(),
    );
    out.insert(
        "markdown-list-item".to_owned(),
        code.markdown_list_marker.to_owned(),
    );
    out.insert(
        "markdown-list-enumeration".to_owned(),
        code.markdown_list_marker.to_owned(),
    );
    out.insert("markdown-image".to_owned(), code.markdown_link.to_owned());
    out.insert("markdown-image-text".to_owned(), code.markdown_body.to_owned());
    out.insert("markdown-code-block".to_owned(), code.markdown_code.to_owned());
    out.insert(
        "surface-diff-add-base".to_owned(),
        code.diff_addition_surface.to_owned(),
    );
    out.insert(
        "surface-diff-add-weak".to_owned(),
        mix_transparent(code.diff_addition_surface, 70),
    );
    out.insert(
        "surface-diff-add-weaker".to_owned(),
        mix_transparent(code.diff_addition_surface, 45),
    );
    out.insert(
        "surface-diff-add-strong".to_owned(),
        mix(code.diff_addition_border, 22, code.diff_addition_surface),
    );
    out.insert(
        "surface-diff-add-stronger".to_owned(),
        mix(code.diff_addition_border, 34, code.diff_addition_surface),
    );
    out.insert(
        "surface-diff-delete-base".to_owned(),
        code.diff_deletion_surface.to_owned(),
    );
    out.insert(
        "surface-diff-delete-weak".to_owned(),
        mix_transparent(code.diff_deletion_surface, 70),
    );
    out.insert(
        "surface-diff-delete-weaker".to_owned(),
        mix_transparent(code.diff_deletion_surface, 45),
    );
    out.insert(
        "surface-diff-delete-strong".to_owned(),
        mix(code.diff_deletion_border, 22, code.diff_deletion_surface),
    );
    out.insert(
        "surface-diff-delete-stronger".to_owned(),
        mix(code.diff_deletion_border, 34, code.diff_deletion_surface),
    );
    out.insert(
        "icon-diff-add-base".to_owned(),
        code.diff_addition_foreground.to_owned(),
    );
    out.insert(
        "icon-diff-add-hover".to_owned(),
        code.diff_addition_foreground.to_owned(),
    );
    out.insert(
        "icon-diff-add-active".to_owned(),
        code.diff_addition_foreground.to_owned(),
    );
    out.insert(
        "icon-diff-delete-base".to_owned(),
        code.diff_deletion_foreground.to_owned(),
    );
    out.insert(
        "icon-diff-delete-hover".to_owned(),
        code.diff_deletion_foreground.to_owned(),
    );
    out.insert(
        "icon-diff-modified-base".to_owned(),
        code.diff_modification_foreground.to_owned(),
    );

    out
}

fn variant(dark: bool) -> ThemeVariant {
    ThemeVariant {
        seeds: None,
        palette: Some(palette(dark)),
        // Values are CSS expressions (`var()`, `color-mix()`), which the engine passes through untouched.
        overrides: Some(legacy(dark)),
        v2_overrides: Some(semantics(dark)),
    }
}

pub fn application_theme() -> DesktopTheme {
    DesktopTheme {
        schema: None,
        name: "Redcode".to_owned(),
        id: APPLICATION_THEME_ID.to_owned(),
        light: variant(false),
        dark: variant(true),
    }
}

pub static APPLICATION_THEME: LazyLock<DesktopTheme> = LazyLock::new(application_theme);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::theme::v2::resolve::resolve_theme_v2;
    use regex::Regex;

    #[test]
    fn application_theme_identity_and_palettes() {
        let theme = application_theme();
        assert_eq!(theme.id, APPLICATION_THEME_ID);
        assert_eq!(theme.name, "Redcode");
        assert_eq!(&*APPLICATION_THEME, &theme);

        let light_palette = theme.light.palette.as_ref().unwrap();
        assert_eq!(light_palette.neutral, "#f4f5f7");
        assert_eq!(light_palette.ink, "#07080a");
        assert_eq!(light_palette.primary, "#ff2056");
        assert_eq!(light_palette.interactive.as_deref(), Some("#305e8e"));
        assert_eq!(light_palette.diff_delete.as_deref(), Some("#d11a46"));

        let dark_palette = theme.dark.palette.as_ref().unwrap();
        assert_eq!(dark_palette.neutral, "#12141b");
        assert_eq!(dark_palette.ink, "#f4f5f7");
        assert_eq!(dark_palette.primary, "#ff2056");
        assert_eq!(dark_palette.interactive.as_deref(), Some("#57a9ff"));
        assert_eq!(dark_palette.diff_delete.as_deref(), Some("#ff6389"));
    }

    #[test]
    fn application_theme_v2_semantics_and_ramps_use_design_system_roles() {
        let theme = application_theme();
        let resolved = resolve_theme_v2(&theme).unwrap();
        let semantic_re =
            Regex::new(r"^v2-(background|text|icon|border|overlay|state|status|agent)-").unwrap();
        let literal_re = Regex::new(r"(?i)#[0-9a-f]{3,8}\b|rgba?\(").unwrap();

        for tokens in [&resolved.light, &resolved.dark] {
            for (name, value) in tokens.iter().filter(|(k, _)| semantic_re.is_match(k)) {
                assert!(
                    !literal_re.is_match(value),
                    "semantic token {name} unexpectedly contained literal color: {value}"
                );
            }
            assert_eq!(tokens["v2-grey-50"], "var(--reddb-color-neutral-0)");
            assert_eq!(
                tokens["v2-grey-300"],
                "color-mix(in srgb, var(--reddb-color-neutral-100) 50%, var(--reddb-color-neutral-200))"
            );
            assert_eq!(tokens["v2-red-400"], "var(--reddb-color-red-400)");
            assert_eq!(tokens["v2-red-600"], "var(--reddb-color-red-600)");
            assert_eq!(
                tokens["v2-elevation-raised"],
                "var(--reddb-shadow-elevation-raised)"
            );
            assert_eq!(
                tokens["v2-elevation-button-neutral"],
                "0 0 0 1px var(--reddb-color-control-edge)"
            );
            assert_eq!(
                tokens["v2-elevation-switch-off"],
                "inset 0 0 0 1px var(--reddb-color-control-edge)"
            );
            assert_eq!(tokens["v2-agent-build-solid"], "var(--reddb-color-primary)");
            assert_eq!(
                tokens["v2-agent-review-solid"],
                "var(--reddb-color-feedback-success-foreground)"
            );
        }

        // Light vs dark specific layer and overlay differences
        assert_eq!(
            resolved.light["v2-background-bg-layer-01"],
            "color-mix(in srgb, var(--reddb-color-foreground) 5%, var(--reddb-color-elevation-base-surface))"
        );
        assert_eq!(
            resolved.dark["v2-background-bg-layer-01"],
            "color-mix(in srgb, var(--reddb-color-foreground) 8%, var(--reddb-color-elevation-base-surface))"
        );
        assert_eq!(
            resolved.light["v2-background-bg-button-neutral"],
            "var(--reddb-color-elevation-raised-surface)"
        );
        assert_eq!(
            resolved.dark["v2-background-bg-button-neutral"],
            "color-mix(in srgb, var(--reddb-color-foreground) 6%, transparent)"
        );
        assert_eq!(
            resolved.light["v2-illustration-illustration-layer-03"],
            "color-mix(in srgb, var(--reddb-color-foreground) 20%, var(--reddb-color-elevation-base-surface))"
        );
        assert_eq!(
            resolved.dark["v2-illustration-illustration-layer-03"],
            "color-mix(in srgb, var(--reddb-color-foreground) 26%, var(--reddb-color-elevation-base-surface))"
        );
    }

    #[test]
    fn application_theme_legacy_overrides_match_design_system_code_colors() {
        let theme = application_theme();
        let light = theme.light.overrides.as_ref().unwrap();
        let dark = theme.dark.overrides.as_ref().unwrap();

        assert_eq!(light.len(), 217);
        assert_eq!(dark.len(), 217);

        assert_eq!(light["syntax-comment"], "#4a5162");
        assert_eq!(dark["syntax-comment"], "#8b91a1");
        assert_eq!(light["syntax-string"], "#23683c");
        assert_eq!(dark["syntax-string"], "#4ade80");
        assert_eq!(light["markdown-horizontal-rule"], "#d3d6de");
        assert_eq!(dark["markdown-horizontal-rule"], "#333949");
        assert_eq!(
            light["surface-diff-add-strong"],
            "color-mix(in srgb, #329556 22%, #d8f9e0)"
        );
        assert_eq!(
            dark["surface-diff-delete-stronger"],
            "color-mix(in srgb, #ff6389 34%, #3f191c)"
        );
        assert_eq!(light["icon-diff-modified-base"], "#735811");
        assert_eq!(dark["icon-diff-modified-base"], "#fbbf24");
    }
}
