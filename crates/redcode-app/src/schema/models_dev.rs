//! 1:1 port of `packages/schema/src/models-dev.ts`.

use crate::schema::event::{Definition, ephemeral, inventory};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogSource {
    Remote,
    File,
    Cache,
    Bundled,
    Empty,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStatus {
    pub source: CatalogSource,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<f64>,
    pub refresh_enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogRefreshOutcome {
    Updated,
    Unchanged,
    Unavailable,
    Disabled,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CatalogRefresh {
    pub outcome: CatalogRefreshOutcome,
    pub catalog: CatalogStatus,
}

pub struct Event;

impl Event {
    pub fn refreshed() -> Definition {
        ephemeral("models-dev.refreshed", None, json!({}))
    }

    pub fn definitions() -> Vec<Definition> {
        inventory(vec![Self::refreshed()])
    }
}
