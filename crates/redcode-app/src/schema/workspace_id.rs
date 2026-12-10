//! 1:1 port of `packages/schema/src/workspace-id.ts`.

use crate::schema::identifier::ascending;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorkspaceID(String);

impl WorkspaceID {
    pub fn create() -> Self {
        Self(format!("wrk_{}", ascending()))
    }

    pub fn ascending(id: Option<&str>) -> Result<Self> {
        match id {
            None | Some("") => Ok(Self::create()),
            Some(existing) => {
                if !existing.starts_with("wrk") {
                    bail!("ID {existing} does not start with wrk");
                }
                Ok(Self(existing.to_owned()))
            }
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorkspaceID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_and_validates_workspace_ids() {
        let created = WorkspaceID::create();
        assert!(created.as_str().starts_with("wrk_"));
        assert!(WorkspaceID::ascending(Some("wrk_123")).is_ok());
        assert!(WorkspaceID::ascending(Some("bad_123")).is_err());
    }
}
