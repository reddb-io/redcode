//! 1:1 port of `packages/app/src/composer/reasoning/state.ts`.

use crate::schema::intelligence::{OnboardingState, Reasoning, Status as IntelligenceStatus};
use crate::util::intelligence_label::{
    Answerish, Outcome, OutcomeInput, State, StateInput, Tone, ToneInput, outcome, state, sureness,
    tone,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// A session's reasoning mode choice: one of the modes, or `default` for the service's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasoningChoice {
    #[default]
    Default,
    Single,
    Dual,
    Observe,
}

impl ReasoningChoice {
    pub fn from_metadata(value: Option<&Value>) -> Self {
        match value.and_then(Value::as_str) {
            Some("single") => Self::Single,
            Some("dual") => Self::Dual,
            Some("observe") => Self::Observe,
            _ => Self::Default,
        }
    }

    pub fn into_reasoning(self) -> Option<Reasoning> {
        match self {
            Self::Default => None,
            Self::Single => Some(Reasoning::Single),
            Self::Dual => Some(Reasoning::Dual),
            Self::Observe => Some(Reasoning::Observe),
        }
    }
}

fn reasoning_str(mode: Reasoning) -> &'static str {
    match mode {
        Reasoning::Single => "single",
        Reasoning::Dual => "dual",
        Reasoning::Observe => "observe",
    }
}

fn onboarding_str(onboarding: OnboardingState) -> &'static str {
    match onboarding {
        OnboardingState::Pending => "pending",
        OnboardingState::Deferred => "deferred",
        OnboardingState::Completed => "completed",
    }
}

#[derive(Clone, Debug, Default)]
pub struct ComposerReasoningHistory {
    pub ready: bool,
    pub errored: bool,
    pub decision: Option<String>,
    pub answers: Option<BTreeMap<String, Answerish>>,
}

#[derive(Clone, Debug, Default)]
pub struct ComposerReasoningSnapshot {
    pub session_id: Option<String>,
    pub session_metadata_reasoning: Option<Value>,
    pub session_status: Option<IntelligenceStatus>,
    pub settings_status: Option<IntelligenceStatus>,
    pub session_error_status: Option<u16>,
    pub settings_error_status: Option<u16>,
    pub has_session_error: bool,
    pub has_settings_error: bool,
    pub history: ComposerReasoningHistory,
}

/// Pure host-independent state model mirroring `createComposerReasoning`.
#[derive(Clone, Debug, Default)]
pub struct ComposerReasoning {
    tick: u64,
    draft: ReasoningChoice,
}

impl ComposerReasoning {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tick(&mut self) {
        self.tick += 1;
    }

    pub fn tick_count(&self) -> u64 {
        self.tick
    }

    pub fn draft_choice(&self) -> ReasoningChoice {
        self.draft
    }

    pub fn is_draft(&self, snapshot: &ComposerReasoningSnapshot) -> bool {
        snapshot.session_id.is_none()
    }

    pub fn override_choice(&self, snapshot: &ComposerReasoningSnapshot) -> ReasoningChoice {
        if snapshot.session_id.is_none() {
            return self.draft;
        }
        ReasoningChoice::from_metadata(snapshot.session_metadata_reasoning.as_ref())
    }

    pub fn current_status<'a>(
        &self,
        snapshot: &'a ComposerReasoningSnapshot,
    ) -> Option<&'a IntelligenceStatus> {
        if snapshot.session_id.is_none() {
            snapshot.settings_status.as_ref()
        } else {
            snapshot.session_status.as_ref()
        }
    }

    pub fn unsupported(&self, snapshot: &ComposerReasoningSnapshot) -> bool {
        if snapshot.session_id.is_some() {
            snapshot.session_error_status == Some(404)
        } else {
            snapshot.settings_error_status == Some(404)
        }
    }

    pub fn failed(&self, snapshot: &ComposerReasoningSnapshot) -> bool {
        let has_err = if snapshot.session_id.is_some() {
            snapshot.has_session_error
        } else {
            snapshot.has_settings_error
        };
        has_err && !self.unsupported(snapshot)
    }

    pub fn mode(&self, snapshot: &ComposerReasoningSnapshot) -> Option<Reasoning> {
        let choice = self.override_choice(snapshot);
        if snapshot.session_id.is_none()
            && let Some(r) = choice.into_reasoning()
        {
            return Some(r);
        }
        self.current_status(snapshot).map(|s| s.effective.reasoning)
    }

    pub fn outcome(&self, snapshot: &ComposerReasoningSnapshot) -> Option<Outcome> {
        outcome(OutcomeInput {
            mode: self.mode(snapshot).map(reasoning_str),
            history_failed: snapshot.history.errored,
            decision: if snapshot.history.ready {
                snapshot.history.decision.as_deref()
            } else {
                None
            },
        })
    }

    pub fn state(&self, snapshot: &ComposerReasoningSnapshot) -> Option<State> {
        state(StateInput {
            failed: self.failed(snapshot),
            onboarding: self
                .current_status(snapshot)
                .map(|s| onboarding_str(s.settings.onboarding)),
            mode: self.mode(snapshot).map(reasoning_str),
            outcome: self.outcome(snapshot),
        })
    }

    pub fn sureness(&self, snapshot: &ComposerReasoningSnapshot) -> Option<f64> {
        if snapshot.history.ready {
            sureness(snapshot.history.answers.as_ref())
        } else {
            None
        }
    }

    pub fn tone(&self, snapshot: &ComposerReasoningSnapshot) -> Tone {
        tone(ToneInput {
            failed: self.failed(snapshot),
            outcome: self.outcome(snapshot),
        })
    }

    /// Sets the draft choice if no session exists yet; otherwise returns the `(session_id, Option<Reasoning>)`
    /// payload to dispatch to `server.intelligence.sessionMode`.
    pub fn set(
        &mut self,
        snapshot: &ComposerReasoningSnapshot,
        choice: ReasoningChoice,
    ) -> Option<(String, Option<Reasoning>)> {
        let Some(ref session_id) = snapshot.session_id else {
            self.draft = choice;
            return None;
        };
        Some((session_id.clone(), choice.into_reasoning()))
    }

    /// Returns the draft choice payload to apply once a session is created, or `None` for `default`.
    pub fn pending_apply(&self) -> Option<Reasoning> {
        self.draft.into_reasoning()
    }
}

pub fn create_composer_reasoning() -> ComposerReasoning {
    ComposerReasoning::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_draft_choice_and_404_unsupported_boundary() {
        let mut reasoning = create_composer_reasoning();
        let draft_snapshot = ComposerReasoningSnapshot::default();
        assert!(reasoning.is_draft(&draft_snapshot));
        assert_eq!(reasoning.override_choice(&draft_snapshot), ReasoningChoice::Default);
        assert_eq!(reasoning.set(&draft_snapshot, ReasoningChoice::Dual), None);
        assert_eq!(reasoning.mode(&draft_snapshot), Some(Reasoning::Dual));
        assert_eq!(reasoning.pending_apply(), Some(Reasoning::Dual));

        let unsupported = ComposerReasoningSnapshot {
            session_id: Some("ses_1".to_owned()),
            session_error_status: Some(404),
            has_session_error: true,
            ..Default::default()
        };
        assert!(reasoning.unsupported(&unsupported));
        assert!(!reasoning.failed(&unsupported));
        assert_eq!(
            reasoning.set(&unsupported, ReasoningChoice::Default),
            Some(("ses_1".to_owned(), None))
        );
    }
}
