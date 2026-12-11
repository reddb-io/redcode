//! Types-first declarations from `packages/gui-extensions/src/review/contract.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Add,
    Del,
    Mix,
}

/// Types-first placeholder for `Changes` contract from `packages/gui-extensions/src/review/contract.ts`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes;
