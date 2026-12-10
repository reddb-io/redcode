//! 1:1 port of `packages/schema/src/session-id.ts`.

use crate::schema::identifier::descending;
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionID(String);

impl SessionID {
    pub fn parse(id: impl Into<String>) -> Result<Self> {
        let s = id.into();
        if !s.starts_with("ses") {
            bail!("SessionID must start with 'ses', got {s:?}");
        }
        Ok(Self(s))
    }

    pub fn create() -> Self {
        Self(format!("ses_{}", descending()))
    }

    pub fn descending(id: Option<&str>) -> Result<Self> {
        match id {
            None => Ok(Self::create()),
            Some(existing) => Self::parse(existing),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionID {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_and_validates_session_ids() {
        let created = SessionID::create();
        assert!(created.as_str().starts_with("ses_"));
        assert_eq!(created.as_str().len(), 30);
        assert!(SessionID::parse("ses_abc").is_ok());
        assert!(SessionID::parse("bad_abc").is_err());
    }
}
