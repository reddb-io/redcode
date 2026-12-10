//! 1:1 port of `packages/schema/src/cost-assessment.ts`.

use crate::schema::schema::NonNegativeInt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostStatus {
    Reported,
    Estimated,
    Unknown,
}

/// The numeric cost is stored alongside this provenance; unknown means that number is only a subtotal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub status: CostStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_digest: Option<String>,
}

/// Counts of accounting records, not provider requests or invoices. Older records stay unclassified.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coverage {
    pub reported: NonNegativeInt,
    pub estimated: NonNegativeInt,
    pub unknown: NonNegativeInt,
    pub legacy: NonNegativeInt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryStatus {
    Empty,
    Reported,
    Estimated,
    Unknown,
    Legacy,
}

/// Classification of an aggregate. Legacy means its full provenance is unavailable; empty means no usage was recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub status: SummaryStatus,
}
