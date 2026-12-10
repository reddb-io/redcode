//! 1:1 port of `packages/schema/src/capability.ts`.

use crate::schema::schema::PositiveInt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Protocol(pub PositiveInt);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Version(pub PositiveInt);

/// Open feature namespace so newer peers remain decodable by older clients.
pub type Features = BTreeMap<String, Version>;

pub fn supports(features: Option<&BTreeMap<String, i64>>, feature: &str, minimum: i64) -> bool {
    features
        .and_then(|map| map.get(feature))
        .is_some_and(|&version| version >= minimum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_feature_support_against_minimum_version() {
        let mut features = BTreeMap::new();
        features.insert("design".into(), 2);
        assert!(supports(Some(&features), "design", 1));
        assert!(supports(Some(&features), "design", 2));
        assert!(!supports(Some(&features), "design", 3));
        assert!(!supports(Some(&features), "missing", 1));
        assert!(!supports(None, "design", 1));
    }
}
