//! 1:1 port of `packages/session-ui/src/pierre/index.ts` and Pierre submodules.

pub mod comment_hover;
pub mod comment_hover_machine;
pub mod commented_lines;
pub mod diff_selection;
pub mod file_find;
pub mod file_runtime;
pub mod file_selection;
pub mod media;
pub mod selection_bridge;
pub mod virtualizer;
pub mod worker;

use crate::session_ui::components::line_comment_styles::LINE_COMMENT_STYLES;
use crate::session_ui::pierre::diff_selection::SelectedLineRange;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffProps {
    pub before_name: String,
    pub before_contents: String,
    pub after_name: String,
    pub after_contents: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_lines: Option<SelectedLineRange>,
    #[serde(default)]
    pub commented_lines: Vec<SelectedLineRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class_name: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiffStyle {
    #[default]
    Unified,
    Split,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PierreDefaultOptions {
    pub theme: &'static str,
    pub theme_type: &'static str,
    pub disable_line_numbers: bool,
    pub overflow: &'static str,
    pub diff_style: DiffStyle,
    pub diff_indicators: &'static str,
    pub line_hover_highlight: &'static str,
    pub disable_background: bool,
    pub expansion_line_count: usize,
    pub hunk_separators: &'static str,
    pub line_diff_type: &'static str,
    pub max_line_diff_length: usize,
    pub max_line_length_for_highlighting: usize,
    pub disable_file_header: bool,
    pub unsafe_css: String,
}

pub const PIERRE_BASE_UNSAFE_CSS: &str = r#"
:host {
  --diffs-bg: var(--opencode-diffs-bg, var(--reddb-color-elevation-sunken-surface, var(--color-background-stronger)));
  --diffs-bg-separator-override: light-dark(
    color-mix(in lab, var(--diffs-bg) 98%, var(--diffs-mixer)),
    color-mix(in lab, var(--diffs-bg) 95%, var(--diffs-mixer))
  );
  text-wrap-style: auto;
}
"#;

pub fn create_default_options(style: Option<DiffStyle>) -> PierreDefaultOptions {
    PierreDefaultOptions {
        theme: "OpenCode",
        theme_type: "system",
        disable_line_numbers: false,
        overflow: "wrap",
        diff_style: style.unwrap_or(DiffStyle::Unified),
        diff_indicators: "bars",
        line_hover_highlight: "both",
        disable_background: false,
        expansion_line_count: 20,
        hunk_separators: "line-info-basic",
        line_diff_type: "word-line",
        max_line_diff_length: 1000,
        max_line_length_for_highlighting: 1000,
        disable_file_header: true,
        unsafe_css: format!("{PIERRE_BASE_UNSAFE_CSS}\n{LINE_COMMENT_STYLES}\n"),
    }
}

pub const STYLE_VARIABLES: &[(&str, &str)] = &[
    (
        "--diffs-font-family",
        "var(--reddb-font-family-mono, var(--font-family-mono))",
    ),
    ("--diffs-font-size", "13px"),
    ("--diffs-line-height", "20px"),
    ("--diffs-tab-size", "2"),
    (
        "--diffs-font-features",
        "var(--font-family-mono--font-feature-settings)",
    ),
    (
        "--diffs-header-font-family",
        "var(--reddb-font-family-sans, var(--font-family-sans))",
    ),
    ("--diffs-gap-block", "0"),
    ("--diffs-gap-style", "0"),
    ("--diffs-min-number-column-width", "3ch"),
];

pub fn style_variables_map() -> BTreeMap<&'static str, &'static str> {
    STYLE_VARIABLES.iter().copied().collect()
}
