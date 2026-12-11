//! 1:1 port of `packages/gui-extensions/src/context/i18n/en.ts`.
//! English-only UI string catalog for the `context` GUI extension (Rule 8: English-only).

use std::collections::BTreeMap;

pub const DICT: &[(&str, &str)] = &[
    ("tab.title", "Context"),
    ("mobile.title", "Usage"),
    ("usage.tokens", "Tokens"),
    ("usage.usage", "Context"),
    ("usage.cost", "Cost"),
    ("cost.unavailable", "Cost unavailable"),
    ("cost.unknown", "Cost unknown"),
    ("cost.partial", "+ Known subtotal; some costs are unknown"),
    ("cost.legacy", "* Cost provenance unavailable"),
    ("cost.estimated", "~ Includes estimated costs"),
    ("stats.knownSubtotal", "Known subtotal"),
    ("usage.view", "View context usage"),
    ("systemPrompt.title", "System Prompt"),
    ("rawMessages.title", "Raw messages"),
    ("export.session", "Export session"),
    ("stats.session", "Session"),
    ("stats.messages", "Messages"),
    ("stats.provider", "Provider"),
    ("stats.model", "Model"),
    ("stats.limit", "Context Limit"),
    ("stats.selectedProvider", "Selected provider"),
    ("stats.selectedModel", "Selected model"),
    ("stats.selectedContext", "Selected model context window"),
    ("stats.selectedInput", "Selected model input limit"),
    ("stats.selectedOutput", "Selected model output limit"),
    ("stats.lastProvider", "Last measured provider"),
    ("stats.lastModel", "Last measured model"),
    ("stats.lastContext", "Last measured context window"),
    ("stats.totalTokens", "Total Tokens"),
    ("stats.usage", "Usage"),
    ("stats.inputTokens", "Input Tokens"),
    ("stats.outputTokens", "Output Tokens"),
    ("stats.reasoningTokens", "Reasoning Tokens"),
    ("stats.cacheTokens", "Cache Tokens (read/write)"),
    ("stats.userMessages", "User Messages"),
    ("stats.assistantMessages", "Assistant Messages"),
    ("stats.totalCost", "Total Cost"),
    ("stats.sessionCreated", "Session Created"),
    ("stats.lastActivity", "Last Activity"),
    ("export.success.title", "Session exported"),
    (
        "export.success.description",
        "Saved session to {{filename}}",
    ),
    ("export.failed.title", "Failed to export session"),
    (
        "export.failed.description",
        "An error occurred while exporting the session",
    ),
    ("usage.latency", "Latency"),
    ("usage.speed", "Speed"),
    ("usage.over", "Over the model's context window"),
    ("stats.budget", "Budget (with subagents)"),
    ("stats.goalBudget", "Goal budget (with subagents)"),
    ("budget.cost", "{{spent}} of {{limit}}"),
    (
        "budget.costUnknown",
        "{{spent}} of {{limit}} (cost partly unknown)",
    ),
    ("budget.tokens", "{{spent}} of {{limit}} tokens"),
    ("budget.reached", "Reached"),
];

pub fn dict() -> BTreeMap<&'static str, &'static str> {
    DICT.iter().copied().collect()
}

pub fn lookup(key: &str) -> Option<&'static str> {
    DICT.iter().find_map(|&(k, v)| (k == key).then_some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_has_unique_non_empty_entries() {
        assert_eq!(DICT.len(), 52);
        let map = dict();
        assert_eq!(map.len(), DICT.len());
        for &(k, v) in DICT {
            assert!(!k.is_empty());
            assert!(!v.is_empty());
            assert_eq!(lookup(k), Some(v));
        }
        assert_eq!(lookup("tab.title"), Some("Context"));
        assert_eq!(lookup("missing.key"), None);
    }
}
