//! 1:1 port of `packages/app/src/composer/reasoning/options.ts`.

use crate::composer::reasoning::state::ReasoningChoice;
use crate::util::intelligence_label::State as IntelligenceState;

pub const REASONING_CHOICES: [ReasoningChoice; 4] = [
    ReasoningChoice::Default,
    ReasoningChoice::Single,
    ReasoningChoice::Observe,
    ReasoningChoice::Dual,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReasoningChoiceKeys {
    pub default: &'static str,
    pub single: &'static str,
    pub observe: &'static str,
    pub dual: &'static str,
}

impl ReasoningChoiceKeys {
    pub const fn get(&self, choice: ReasoningChoice) -> &'static str {
        match choice {
            ReasoningChoice::Default => self.default,
            ReasoningChoice::Single => self.single,
            ReasoningChoice::Observe => self.observe,
            ReasoningChoice::Dual => self.dual,
        }
    }
}

pub const REASONING_CHOICE_KEYS: ReasoningChoiceKeys = ReasoningChoiceKeys {
    default: "composer.reasoning.option.default",
    single: "composer.reasoning.option.single",
    observe: "composer.reasoning.option.observe",
    dual: "composer.reasoning.option.dual",
};

pub const fn reasoning_choice_key(choice: ReasoningChoice) -> &'static str {
    REASONING_CHOICE_KEYS.get(choice)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateKeys {
    pub offline: &'static str,
    pub setup: &'static str,
    pub observing: &'static str,
    pub unavailable: &'static str,
    pub unsure: &'static str,
    pub flagged: &'static str,
}

impl StateKeys {
    pub const fn get(&self, state: IntelligenceState) -> &'static str {
        match state {
            IntelligenceState::Offline => self.offline,
            IntelligenceState::Setup => self.setup,
            IntelligenceState::Observing => self.observing,
            IntelligenceState::Unavailable => self.unavailable,
            IntelligenceState::Unsure => self.unsure,
            IntelligenceState::Flagged => self.flagged,
        }
    }
}

/// The same words as the TUI footer (`IntelligenceLabel.labels`).
pub const STATE_KEYS: StateKeys = StateKeys {
    offline: "composer.reasoning.state.offline",
    setup: "composer.reasoning.state.setup",
    observing: "composer.reasoning.state.observing",
    unavailable: "composer.reasoning.state.unavailable",
    unsure: "composer.reasoning.state.unsure",
    flagged: "composer.reasoning.state.flagged",
};

pub const fn state_key(state: IntelligenceState) -> &'static str {
    STATE_KEYS.get(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasoning_choices_and_keys_match_ts_definitions() {
        assert_eq!(
            REASONING_CHOICES,
            [
                ReasoningChoice::Default,
                ReasoningChoice::Single,
                ReasoningChoice::Observe,
                ReasoningChoice::Dual,
            ]
        );
        assert_eq!(
            reasoning_choice_key(ReasoningChoice::Default),
            "composer.reasoning.option.default"
        );
        assert_eq!(
            reasoning_choice_key(ReasoningChoice::Single),
            "composer.reasoning.option.single"
        );
        assert_eq!(
            reasoning_choice_key(ReasoningChoice::Observe),
            "composer.reasoning.option.observe"
        );
        assert_eq!(
            reasoning_choice_key(ReasoningChoice::Dual),
            "composer.reasoning.option.dual"
        );
    }

    #[test]
    fn state_keys_cover_every_intelligence_state() {
        assert_eq!(
            state_key(IntelligenceState::Offline),
            "composer.reasoning.state.offline"
        );
        assert_eq!(
            state_key(IntelligenceState::Setup),
            "composer.reasoning.state.setup"
        );
        assert_eq!(
            state_key(IntelligenceState::Observing),
            "composer.reasoning.state.observing"
        );
        assert_eq!(
            state_key(IntelligenceState::Unavailable),
            "composer.reasoning.state.unavailable"
        );
        assert_eq!(
            state_key(IntelligenceState::Unsure),
            "composer.reasoning.state.unsure"
        );
        assert_eq!(
            state_key(IntelligenceState::Flagged),
            "composer.reasoning.state.flagged"
        );
    }
}
