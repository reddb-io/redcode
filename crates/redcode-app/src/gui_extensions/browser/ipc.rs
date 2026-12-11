//! Types-first declarations from `packages/gui-extensions/src/browser/ipc.ts`.

pub use super::connection::{BrowserPaneClient as BrowserPane, PaneEvent};
use crate::plugin_browser::rpc::Ref as BrowserRef;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaneElement {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<BrowserRef>,
    pub selector: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}
