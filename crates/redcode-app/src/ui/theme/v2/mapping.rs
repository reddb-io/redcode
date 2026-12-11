//! 1:1 port of `packages/ui/src/theme/v2/mapping.ts`.

use std::collections::BTreeMap;

use super::super::types::V2ColorValue;
use super::avatar::{V2_AVATAR_DARK, V2_AVATAR_LIGHT};

fn css_ref(name: &str) -> V2ColorValue {
    format!("var(--{name})")
}

fn insert_pairs(map: &mut BTreeMap<String, V2ColorValue>, pairs: &[(&str, &str)]) {
    for &(k, v) in pairs {
        map.insert(k.to_owned(), v.to_owned());
    }
}

fn insert_status_tokens(map: &mut BTreeMap<String, V2ColorValue>, dark: bool) {
    let step = if dark { 500 } else { 800 };
    map.insert(
        "v2-status-attention".to_owned(),
        css_ref(&format!("v2-yellow-{step}")),
    );
    map.insert(
        "v2-status-working".to_owned(),
        css_ref(&format!("v2-blue-{step}")),
    );
    map.insert("v2-status-queued".to_owned(), css_ref("v2-text-text-muted"));
    map.insert(
        "v2-status-failed".to_owned(),
        css_ref(&format!("v2-red-{step}")),
    );
    map.insert("v2-status-done".to_owned(), css_ref("v2-text-text-base"));
}

fn light_semantics() -> BTreeMap<String, V2ColorValue> {
    let mut map = BTreeMap::new();
    let entries: &[(&str, V2ColorValue)] = &[
        ("v2-background-bg-base", css_ref("v2-grey-100")),
        ("v2-background-bg-deep", css_ref("v2-grey-200")),
        ("v2-background-bg-layer-01", css_ref("v2-grey-300")),
        ("v2-background-bg-layer-02", css_ref("v2-grey-400")),
        ("v2-background-bg-layer-03", css_ref("v2-grey-500")),
        ("v2-background-bg-layer-04", css_ref("v2-grey-600")),
        ("v2-background-bg-inverse", css_ref("v2-grey-1000")),
        ("v2-background-bg-contrast", css_ref("v2-grey-900")),
        (
            "v2-background-bg-icon-button-contrast",
            css_ref("v2-background-bg-contrast"),
        ),
        ("v2-background-bg-button-neutral", css_ref("v2-grey-100")),
        ("v2-background-bg-accent", css_ref("v2-blue-600")),
        ("v2-background-bg-code-path", css_ref("v2-cyan-100")),
        ("v2-text-text-inverse", css_ref("v2-grey-100")),
        ("v2-text-text-contrast", css_ref("v2-grey-100")),
        ("v2-text-text-accent", css_ref("v2-blue-600")),
        ("v2-text-text-accent-hover", css_ref("v2-blue-700")),
        ("v2-text-text-code-accent", css_ref("v2-blue-900")),
        ("v2-text-text-code-path", css_ref("v2-blue-900")),
        ("v2-border-border-muted", css_ref("v2-alpha-dark-8")),
        ("v2-border-border-base", css_ref("v2-alpha-dark-10")),
        ("v2-border-border-strong", css_ref("v2-alpha-dark-20")),
        ("v2-border-border-inverse", css_ref("v2-grey-1000")),
        ("v2-border-border-focus", css_ref("v2-blue-500")),
        ("v2-overlay-simple-overlay-hover", css_ref("v2-alpha-dark-4")),
        (
            "v2-overlay-simple-overlay-pressed",
            css_ref("v2-alpha-dark-8"),
        ),
        (
            "v2-overlay-simple-overlay-contrast-hover",
            css_ref("v2-alpha-light-12"),
        ),
        (
            "v2-overlay-simple-overlay-contrast-pressed",
            css_ref("v2-alpha-light-24"),
        ),
        (
            "v2-overlay-simple-overlay-scrim",
            css_ref("v2-alpha-dark-40"),
        ),
        (
            "v2-overlay-gradient-depth-overlay-depth-top",
            css_ref("v2-alpha-light-100"),
        ),
        (
            "v2-overlay-gradient-depth-overlay-depth-bot",
            css_ref("v2-alpha-light-0"),
        ),
        ("v2-overlay-simple-tab-active-scrim", "#fafafa00".to_owned()),
        ("v2-overlay-simple-tab-hover-scrim", "#eeeeee00".to_owned()),
        ("v2-overlay-simple-tab-scrim", "#fafafa00".to_owned()),
        ("v2-state-bg-success", css_ref("v2-green-100")),
        ("v2-state-fg-success", css_ref("v2-green-800")),
        ("v2-state-border-success", css_ref("v2-green-300")),
        ("v2-state-bg-warning", css_ref("v2-yellow-100")),
        ("v2-state-fg-warning", css_ref("v2-yellow-800")),
        ("v2-state-border-warning", css_ref("v2-yellow-300")),
        ("v2-state-bg-danger", css_ref("v2-red-100")),
        ("v2-state-fg-danger", css_ref("v2-red-800")),
        ("v2-state-border-danger", css_ref("v2-red-300")),
        ("v2-state-bg-info", css_ref("v2-blue-200")),
        ("v2-state-fg-info", css_ref("v2-blue-800")),
        ("v2-state-border-info", css_ref("v2-blue-300")),
        ("v2-agent-plan-solid", css_ref("v2-pink-800")),
        ("v2-agent-plan-border", "rgba(200, 61, 139, 0.20)".to_owned()),
        (
            "v2-agent-plan-background",
            "rgba(253, 236, 243, 0.10)".to_owned(),
        ),
        ("v2-agent-build-solid", css_ref("v2-blue-800")),
        ("v2-agent-build-border", "rgba(44, 71, 200, 0.20)".to_owned()),
        (
            "v2-agent-build-background",
            "rgba(236, 241, 254, 0.10)".to_owned(),
        ),
        ("v2-agent-explore-solid", css_ref("v2-yellow-900")),
        (
            "v2-agent-explore-border",
            "rgba(203, 159, 52, 0.20)".to_owned(),
        ),
        (
            "v2-agent-explore-background",
            "rgba(254, 250, 236, 0.1)".to_owned(),
        ),
        ("v2-agent-review-solid", css_ref("v2-green-800")),
        ("v2-agent-writer-solid", css_ref("v2-purple-700")),
        (
            "v2-elevation-raised",
            "0px 2px 4px 0px var(--v2-alpha-dark-4), 0px 1px 2px -1px var(--v2-alpha-dark-8), 0px 0px 0px 0.5px var(--v2-alpha-dark-12), 0px 0px 0px 0px var(--v2-alpha-dark-0)".to_owned(),
        ),
        (
            "v2-elevation-floating",
            "0px 8px 16px 0px var(--v2-alpha-dark-4), 0px 4px 8px 0px var(--v2-alpha-dark-8), 0px 0px 0px 0.5px var(--v2-alpha-dark-12), 0px 0px 0px 0px var(--v2-alpha-dark-0)".to_owned(),
        ),
        (
            "v2-elevation-overlay",
            "0px 16px 32px 0px var(--v2-alpha-dark-4), 0px 8px 16px 0px var(--v2-alpha-dark-8), 0px 0px 0px 0.5px var(--v2-alpha-dark-12), 0px 0px 0px 0px var(--v2-alpha-dark-0)".to_owned(),
        ),
        (
            "v2-elevation-button-neutral",
            "0px 1px 1.5px 0px var(--v2-alpha-dark-10), 0px 0px 0px 0.5px var(--v2-alpha-dark-14), 0px 0px 0px 0px var(--v2-alpha-dark-0)".to_owned(),
        ),
        (
            "v2-elevation-button-contrast",
            "0px 1px 1.5px 0px var(--v2-alpha-dark-20), 0px 0px 0px 0.5px var(--v2-grey-800), inset 0px 1px 2px 0px var(--v2-alpha-light-14), inset 0px -1px 2px 0px var(--v2-alpha-dark-6), 0px 0px 0px 0px var(--v2-alpha-dark-0)".to_owned(),
        ),
        (
            "v2-elevation-elements",
            "0px 0.5px 0.5px 0px var(--v2-alpha-dark-40)".to_owned(),
        ),
        (
            "v2-elevation-switch-off",
            "inset 0px 1px 1px 0px var(--v2-alpha-dark-8), inset 0px 0.5px 0.5px 0px var(--v2-alpha-dark-8), inset 0px 0px 0px 0.5px var(--v2-alpha-dark-10)".to_owned(),
        ),
        (
            "v2-elevation-switch-on",
            "inset 0px 2px 2px 0px var(--v2-alpha-dark-10), inset 0px 1px 1px 0px var(--v2-alpha-dark-10), inset 0px 0px 0px 0.5px var(--v2-alpha-dark-20)".to_owned(),
        ),
        (
            "v2-illustration-illustration-layer-01",
            css_ref("v2-grey-300"),
        ),
        (
            "v2-illustration-illustration-layer-02",
            css_ref("v2-grey-400"),
        ),
        (
            "v2-illustration-illustration-layer-03",
            css_ref("v2-grey-500"),
        ),
    ];

    for (k, v) in entries {
        map.insert((*k).to_owned(), v.clone());
    }
    insert_status_tokens(&mut map, false);
    insert_pairs(&mut map, V2_AVATAR_LIGHT);
    map
}

fn dark_semantics() -> BTreeMap<String, V2ColorValue> {
    let mut map = BTreeMap::new();
    let entries: &[(&str, V2ColorValue)] = &[
        ("v2-background-bg-base", css_ref("v2-grey-1000")),
        ("v2-background-bg-deep", css_ref("v2-grey-1100")),
        ("v2-background-bg-layer-01", css_ref("v2-grey-800")),
        ("v2-background-bg-layer-02", css_ref("v2-grey-600")),
        ("v2-background-bg-layer-03", css_ref("v2-grey-500")),
        ("v2-background-bg-layer-04", css_ref("v2-grey-400")),
        ("v2-background-bg-inverse", css_ref("v2-grey-100")),
        ("v2-background-bg-contrast", css_ref("v2-grey-700")),
        (
            "v2-background-bg-icon-button-contrast",
            css_ref("v2-grey-400"),
        ),
        (
            "v2-background-bg-button-neutral",
            css_ref("v2-alpha-light-6"),
        ),
        ("v2-background-bg-accent", css_ref("v2-blue-600")),
        ("v2-background-bg-code-path", css_ref("v2-cyan-1200")),
        ("v2-text-text-inverse", css_ref("v2-grey-1000")),
        ("v2-text-text-contrast", css_ref("v2-grey-100")),
        ("v2-text-text-accent", css_ref("v2-blue-400")),
        ("v2-text-text-accent-hover", css_ref("v2-blue-300")),
        ("v2-text-text-code-accent", css_ref("v2-blue-400")),
        ("v2-text-text-code-path", css_ref("v2-blue-300")),
        ("v2-border-border-muted", css_ref("v2-alpha-light-8")),
        ("v2-border-border-base", css_ref("v2-alpha-light-10")),
        ("v2-border-border-strong", css_ref("v2-alpha-light-20")),
        ("v2-border-border-inverse", css_ref("v2-grey-100")),
        ("v2-border-border-focus", css_ref("v2-blue-500")),
        (
            "v2-overlay-simple-overlay-hover",
            css_ref("v2-alpha-light-6"),
        ),
        (
            "v2-overlay-simple-overlay-pressed",
            css_ref("v2-alpha-light-10"),
        ),
        (
            "v2-overlay-simple-overlay-contrast-hover",
            css_ref("v2-alpha-dark-24"),
        ),
        (
            "v2-overlay-simple-overlay-contrast-pressed",
            css_ref("v2-alpha-dark-40"),
        ),
        (
            "v2-overlay-simple-overlay-scrim",
            css_ref("v2-alpha-dark-60"),
        ),
        (
            "v2-overlay-gradient-depth-overlay-depth-top",
            css_ref("v2-alpha-light-100"),
        ),
        (
            "v2-overlay-gradient-depth-overlay-depth-bot",
            css_ref("v2-alpha-light-0"),
        ),
        ("v2-overlay-simple-tab-active-scrim", "#24242400".to_owned()),
        ("v2-overlay-simple-tab-hover-scrim", "#3a3a3a00".to_owned()),
        ("v2-overlay-simple-tab-scrim", "#08080800".to_owned()),
        ("v2-state-bg-success", css_ref("v2-green-1200")),
        ("v2-state-fg-success", css_ref("v2-green-500")),
        ("v2-state-border-success", css_ref("v2-green-900")),
        ("v2-state-bg-warning", css_ref("v2-yellow-1200")),
        ("v2-state-fg-warning", css_ref("v2-yellow-500")),
        ("v2-state-border-warning", css_ref("v2-yellow-900")),
        ("v2-state-bg-danger", css_ref("v2-red-1200")),
        ("v2-state-fg-danger", css_ref("v2-red-500")),
        ("v2-state-border-danger", css_ref("v2-red-900")),
        ("v2-state-bg-info", css_ref("v2-blue-1200")),
        ("v2-state-fg-info", css_ref("v2-blue-500")),
        ("v2-state-border-info", css_ref("v2-blue-900")),
        ("v2-agent-plan-solid", css_ref("v2-pink-400")),
        (
            "v2-agent-plan-border",
            "rgba(247, 153, 198, 0.20)".to_owned(),
        ),
        (
            "v2-agent-plan-background",
            "rgba(170, 53, 118, 0.05)".to_owned(),
        ),
        ("v2-agent-build-solid", css_ref("v2-blue-300")),
        (
            "v2-agent-build-border",
            "rgba(162, 188, 255, 0.20)".to_owned(),
        ),
        (
            "v2-agent-build-background",
            "rgba(38, 63, 169, 0.05)".to_owned(),
        ),
        ("v2-agent-explore-solid", css_ref("v2-yellow-300")),
        (
            "v2-agent-explore-border",
            "rgba(243, 218, 155, 0.20)".to_owned(),
        ),
        (
            "v2-agent-explore-background",
            "rgba(172, 136, 51, 0.05)".to_owned(),
        ),
        ("v2-agent-review-solid", css_ref("v2-green-300")),
        ("v2-agent-writer-solid", css_ref("v2-purple-400")),
        (
            "v2-elevation-raised",
            "0px 2px 4px 0px var(--v2-alpha-dark-30), 0px 1px 2px 0px var(--v2-alpha-dark-30), 0px 0px 0px 0.5px var(--v2-alpha-light-16), 0px -0.5px 0px 0px var(--v2-alpha-light-6)".to_owned(),
        ),
        (
            "v2-elevation-floating",
            "0px 8px 16px 0px var(--v2-alpha-dark-30), 0px 4px 8px 0px var(--v2-alpha-dark-30), 0px 0px 0px 0.5px var(--v2-alpha-light-16), 0px -0.5px 0px 0px var(--v2-alpha-light-6)".to_owned(),
        ),
        (
            "v2-elevation-overlay",
            "0px 16px 32px 0px var(--v2-alpha-dark-30), 0px 8px 16px 0px var(--v2-alpha-dark-30), 0px 0px 0px 0.5px var(--v2-alpha-light-16), 0px -0.5px 0px 0px var(--v2-alpha-light-6)".to_owned(),
        ),
        (
            "v2-elevation-button-neutral",
            "0px 1px 2px 0px var(--v2-alpha-dark-40), 0px 0px 0px 0.5px var(--v2-alpha-light-20), 0px -0.5px 0px 0px var(--v2-alpha-light-10)".to_owned(),
        ),
        (
            "v2-elevation-button-contrast",
            "0px 1px 2px 0px var(--v2-alpha-dark-40), 0px 0px 0px 0.5px var(--v2-alpha-light-40), inset 0px 0px 0px 0px var(--v2-alpha-light-0), inset 0px 0px 0px 0px var(--v2-alpha-light-0), 0px -0.5px 0px 0px var(--v2-alpha-light-30)".to_owned(),
        ),
        (
            "v2-elevation-elements",
            "0px 0.5px 0.5px 0px var(--v2-alpha-dark-40)".to_owned(),
        ),
        (
            "v2-elevation-switch-off",
            "inset 0px -0.5px 0px 0px var(--v2-alpha-light-10), inset 0px 0px 0px 0px var(--v2-alpha-light-0), inset 0px 0px 0px 0.5px var(--v2-alpha-light-16)".to_owned(),
        ),
        (
            "v2-elevation-switch-on",
            "inset 0px -0.5px 0px 0px var(--v2-alpha-light-10), inset 0px 0px 0px 0px var(--v2-alpha-light-0), inset 0px 0px 0px 0.5px var(--v2-alpha-light-16)".to_owned(),
        ),
        (
            "v2-illustration-illustration-layer-01",
            css_ref("v2-grey-900"),
        ),
        (
            "v2-illustration-illustration-layer-02",
            css_ref("v2-grey-800"),
        ),
        (
            "v2-illustration-illustration-layer-03",
            css_ref("v2-grey-700"),
        ),
    ];

    for (k, v) in entries {
        map.insert((*k).to_owned(), v.clone());
    }
    insert_status_tokens(&mut map, true);
    insert_pairs(&mut map, V2_AVATAR_DARK);
    map
}

pub fn map_v2_semantics(is_dark: bool) -> BTreeMap<String, V2ColorValue> {
    if is_dark {
        dark_semantics()
    } else {
        light_semantics()
    }
}

pub fn merge_v2_tokens(
    layers: &[&BTreeMap<String, V2ColorValue>],
) -> BTreeMap<String, V2ColorValue> {
    let mut out = BTreeMap::new();
    for layer in layers {
        for (k, v) in *layer {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}
