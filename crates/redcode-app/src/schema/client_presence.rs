//! 1:1 port of `packages/schema/src/client-presence.ts`.

use crate::schema::schema::NonNegativeInt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Desktop,
    Web,
    Tui,
    Cli,
    Api,
    Automation,
    Worker,
    Unknown,
}

pub const SURFACE_HEADER: &str = "x-redcode-surface";
pub const CLIENT_ID_HEADER: &str = "x-redcode-client-id";
pub const VERSION_HEADER: &str = "x-redcode-client-version";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub total: NonNegativeInt,
    pub desktop: NonNegativeInt,
    pub web: NonNegativeInt,
    pub tui: NonNegativeInt,
    pub cli: NonNegativeInt,
    pub api: NonNegativeInt,
    pub automation: NonNegativeInt,
    pub worker: NonNegativeInt,
    pub unknown: NonNegativeInt,
}
