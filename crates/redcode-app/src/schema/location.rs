//! Types-first placeholder for `packages/schema/src/location.ts` (full port pending).

use crate::schema::schema::AbsolutePath;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub directory: AbsolutePath,
    #[serde(rename = "workspaceID", skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
}

/// Types-first namespace marker until `packages/schema/src/location.ts` is ported in full.
pub type Location = Ref;
