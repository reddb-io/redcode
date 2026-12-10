//! 1:1 port of `packages/schema/src/schema.ts`.

use anyhow::{Result, bail};
use serde::{Deserialize, Deserializer, Serialize, de};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct PositiveInt(i64);

impl<'de> Deserialize<'de> for PositiveInt {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = i64::deserialize(deserializer)?;
        Self::new(value).map_err(de::Error::custom)
    }
}

impl PositiveInt {
    pub fn new(value: i64) -> Result<Self> {
        if value <= 0 {
            bail!("PositiveInt must be > 0, got {value}");
        }
        Ok(Self(value))
    }

    pub fn value(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct NonNegativeInt(i64);

impl<'de> Deserialize<'de> for NonNegativeInt {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = i64::deserialize(deserializer)?;
        Self::new(value).map_err(de::Error::custom)
    }
}

impl NonNegativeInt {
    pub fn new(value: i64) -> Result<Self> {
        if value < 0 {
            bail!("NonNegativeInt must be >= 0, got {value}");
        }
        Ok(Self(value))
    }

    pub fn value(self) -> i64 {
        self.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RelativePath(pub String);

impl RelativePath {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AbsolutePath(pub String);

impl AbsolutePath {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AbsolutePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Effect `Schema.optionalKey` / `optional` combinator equivalent in Rust.
pub fn optional<T>(value: Option<T>) -> Option<T> {
    value
}

/// Effect `statics` helper equivalent: attaches computed companion methods/values to a schema value.
pub fn statics<S, M>(schema: S, methods: impl FnOnce(&S) -> M) -> (S, M) {
    let extra = methods(&schema);
    (schema, extra)
}

/// Epoch-millisecond UTC timestamp wrapper matching `DateTimeUtcFromMillis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DateTimeUtcFromMillis(pub i64);

impl DateTimeUtcFromMillis {
    pub fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    pub fn to_epoch_millis(self) -> i64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_positive_and_non_negative_integers_and_branded_paths() {
        assert!(PositiveInt::new(0).is_err());
        assert!(PositiveInt::new(-1).is_err());
        assert_eq!(PositiveInt::new(5).unwrap().value(), 5);

        assert!(NonNegativeInt::new(-1).is_err());
        assert_eq!(NonNegativeInt::new(0).unwrap().value(), 0);

        let rel = RelativePath::new("src/main.rs");
        let abs = AbsolutePath::new("/repo/src/main.rs");
        assert_eq!(rel.as_str(), "src/main.rs");
        assert_eq!(abs.as_str(), "/repo/src/main.rs");

        let ts = DateTimeUtcFromMillis::from_millis(1_700_000_000_000);
        assert_eq!(ts.to_epoch_millis(), 1_700_000_000_000);
    }
}
