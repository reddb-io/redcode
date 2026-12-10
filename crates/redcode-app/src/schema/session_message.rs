//! Types-first placeholder for `packages/schema/src/session-message.ts` (full port pending).

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ID(pub String);

impl fmt::Display for ID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Types-first namespace marker until `packages/schema/src/session-message.ts` is ported in full.
pub type SessionMessage = ID;
