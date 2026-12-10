//! 1:1 port of `packages/schema/src/token-usage.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CacheUsage {
    pub read: f64,
    pub write: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Info {
    pub input: f64,
    pub output: f64,
    pub reasoning: f64,
    pub cache: CacheUsage,
}

pub fn total(tokens: &Info) -> f64 {
    tokens.input + tokens.output + tokens.reasoning + tokens.cache.read + tokens.cache.write
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_every_token_category() {
        assert_eq!(
            total(&Info {
                input: 1.0,
                output: 2.0,
                reasoning: 4.0,
                cache: CacheUsage {
                    read: 8.0,
                    write: 16.0,
                },
            }),
            31.0
        );
    }

    #[test]
    fn supports_zero_and_large_usage_totals_without_rounding() {
        assert_eq!(total(&Info::default()), 0.0);
        assert_eq!(
            total(&Info {
                input: 1_000_000_000.0,
                output: 2_000_000_000.0,
                reasoning: 3.0,
                cache: CacheUsage {
                    read: 4_000_000_000.0,
                    write: 5.0,
                },
            }),
            7_000_000_008.0
        );
    }
}
