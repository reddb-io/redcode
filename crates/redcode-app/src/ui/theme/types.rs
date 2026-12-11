//! 1:1 port of `packages/ui/src/theme/types.ts`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub type HexColor = String;
pub type ThemeToken = String;
pub type CssVarRef = String;
pub type ColorValue = String;
pub type V2ColorValue = String;
pub type ResolvedTheme = BTreeMap<ThemeToken, ColorValue>;
pub type ResolvedV2Theme = BTreeMap<String, V2ColorValue>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OklchColor {
    /// Lightness 0-1
    pub l: f64,
    /// Chroma 0-0.4+
    pub c: f64,
    /// Hue 0-360
    pub h: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeSeedColors {
    pub neutral: HexColor,
    pub primary: HexColor,
    pub success: HexColor,
    pub warning: HexColor,
    pub error: HexColor,
    pub info: HexColor,
    pub interactive: HexColor,
    pub diff_add: HexColor,
    pub diff_delete: HexColor,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePaletteColors {
    pub neutral: HexColor,
    pub ink: HexColor,
    pub primary: HexColor,
    pub success: HexColor,
    pub warning: HexColor,
    pub error: HexColor,
    pub info: HexColor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<HexColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactive: Option<HexColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_add: Option<HexColor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_delete: Option<HexColor>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeVariant {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seeds: Option<ThemeSeedColors>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<ThemePaletteColors>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrides: Option<BTreeMap<String, ColorValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v2_overrides: Option<BTreeMap<String, V2ColorValue>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopTheme {
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub name: String,
    pub id: String,
    pub light: ThemeVariant,
    pub dark: ThemeVariant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenCategory {
    Background,
    Surface,
    Text,
    Border,
    Icon,
    Input,
    Button,
    Syntax,
    Markdown,
    Diff,
    Avatar,
}
