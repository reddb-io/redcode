//! Types-first declarations from `packages/app/src/runtime/platform/platform.tsx`.

use serde::{Deserialize, Serialize};
use std::future::Future;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlatformKind {
    Desktop,
    Web,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveFileOptions {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_path: Option<String>,
}

pub trait Platform {
    fn save_file(
        &self,
        options: SaveFileOptions,
        content: String,
    ) -> Option<impl Future<Output = bool>>;
}
