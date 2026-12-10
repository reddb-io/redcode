//! 1:1 port of `packages/app/src/workspaces/files/types.ts`.

use crate::runtime::persistence::schema::de_optional_lossy;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSelection {
    pub start_line: f64,
    pub start_char: f64,
    pub end_line: f64,
    pub end_char: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineSide {
    Additions,
    Deletions,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedLineRange {
    pub start: f64,
    pub end: f64,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub side: Option<LineSide>,
    #[serde(
        default,
        deserialize_with = "de_optional_lossy",
        skip_serializing_if = "Option::is_none"
    )]
    pub end_side: Option<LineSide>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileViewState {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_top: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_left: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_lines: Option<Option<SelectedLineRange>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileState {
    pub path: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loaded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loading: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_found: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Value>,
}

pub fn selection_from_lines(range: &SelectedLineRange) -> FileSelection {
    let start_line = range.start.min(range.end);
    let end_line = range.start.max(range.end);

    FileSelection {
        start_line,
        end_line,
        start_char: 0.0,
        end_char: 0.0,
    }
}
