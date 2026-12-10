//! 1:1 port of `packages/schema/src/money.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct USD(pub f64);

impl USD {
    pub const ZERO: Self = Self(0.0);

    pub fn zero() -> Self {
        Self::ZERO
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct USDPerMillionTokens(pub f64);

impl USDPerMillionTokens {
    pub const ZERO: Self = Self(0.0);

    pub fn zero() -> Self {
        Self::ZERO
    }
}
