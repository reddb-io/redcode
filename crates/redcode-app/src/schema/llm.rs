//! 1:1 port of `packages/schema/src/llm.ts`.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    Error,
    Unknown,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_wire_literals() {
        let json = serde_json::to_string(&FinishReason::ToolCalls).unwrap();
        assert_eq!(json, r#""tool-calls""#);
        assert_eq!(
            serde_json::from_str::<FinishReason>(r#""content-filter""#).unwrap(),
            FinishReason::ContentFilter
        );
    }
}
