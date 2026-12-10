//! Types-first declarations from `packages/gui-extensions/src/microsoft-office/word-protocol.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum WordLink {
    Internal { bookmark: String },
    External { url: String },
}
