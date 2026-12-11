//! 1:1 port of `packages/app/src/composer/adapter.ts`.

use crate::composer::submit::TrackSessionCommitFn;
use crate::schema::connection;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub type ComposerDelivery = crate::composer::submit::ComposerDelivery;
pub type ComposerSelection = crate::composer::submit::ComposerSelection;
pub type ComposerSession = crate::composer::submit::ComposerSession;
pub type ActiveComposerAdapter = crate::composer::submit::ActiveComposerAdapter;
pub type NewSessionComposerAdapter = crate::composer::submit::NewSessionComposerAdapter;
pub type ComposerAdapter = crate::composer::submit::ComposerAdapter;

pub use crate::composer::reasoning::state::ComposerReasoning;
pub use crate::composer::submission_state::ComposerStateTarget;

pub type AgentColorFn = Arc<dyn Fn(&str) -> String + Send + Sync>;
pub type AgentSelectFn = Arc<dyn Fn(Option<&str>) + Send + Sync>;
pub type SelectedModelAccessor = Arc<dyn Fn() -> Option<ComposerSelectedModel> + Send + Sync>;
pub type ModelReadyAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type VariantCurrentAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type VariantListAccessor = Arc<dyn Fn() -> Vec<String> + Send + Sync>;
pub type VariantSetFn = Arc<dyn Fn(Option<&str>) + Send + Sync>;

pub type QueueCountAccessor = Arc<dyn Fn() -> usize + Send + Sync>;
pub type QueueBoolAccessor = Arc<dyn Fn() -> bool + Send + Sync>;
pub type QueueDeliveryAccessor = Arc<dyn Fn() -> ComposerDelivery + Send + Sync>;
pub type QueueAlternateAccessor = Arc<dyn Fn() -> Option<ComposerDelivery> + Send + Sync>;
pub type QueueEditingAccessor = Arc<dyn Fn() -> Option<String> + Send + Sync>;
pub type QueueConfirmEditFn = Arc<dyn Fn(ComposerDelivery) + Send + Sync>;
pub type QueueCancelEditFn = Arc<dyn Fn() + Send + Sync>;
pub type QueueEditFirstFn = Arc<dyn Fn() -> bool + Send + Sync>;

/// Agent descriptor exposed to composer controls.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerAgentInfo {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    pub mode: String,
}

/// Agent selection controls exposed by `ComposerControls`.
#[derive(Clone)]
pub struct ComposerAgentControls {
    pub available: Vec<ComposerAgentInfo>,
    pub options: Vec<String>,
    /// The agent's identity colour, a CSS colour for marks (see `agentColor`).
    pub color: AgentColorFn,
    pub current: String,
    pub visible: bool,
    pub select: AgentSelectFn,
}

/// Input modalities a selected model reads natively.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInputCapabilities {
    pub image: bool,
    pub pdf: bool,
}

/// Capabilities metadata carried on the currently selected model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelCapabilities {
    pub input: ModelInputCapabilities,
}

/// Model descriptor returned by `ComposerModelSelection::current`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerSelectedModel {
    pub id: String,
    #[serde(rename = "providerID")]
    pub provider_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection: Option<connection::Ref>,
    pub capabilities: ModelCapabilities,
}

/// Model variant controls nested inside `ComposerModelSelection`.
#[derive(Clone)]
pub struct ComposerVariantSelection {
    pub current: VariantCurrentAccessor,
    pub list: VariantListAccessor,
    pub set: VariantSetFn,
}

/// Model selection contract mirrored from `ModelSelection` for composer controls.
#[derive(Clone)]
pub struct ComposerModelSelection {
    pub ready: ModelReadyAccessor,
    pub current: SelectedModelAccessor,
    pub variant: ComposerVariantSelection,
    pub track_session_commit: Option<TrackSessionCommitFn>,
}

/// Model controls exposed by `ComposerControls`.
#[derive(Clone)]
pub struct ComposerModelControls {
    pub selection: ComposerModelSelection,
    pub paid: bool,
    pub loading: bool,
}

/// Controls bundle for the active or draft composer.
#[derive(Clone)]
pub struct ComposerControls {
    pub agents: ComposerAgentControls,
    pub model: ComposerModelControls,
}

/// Contract between the composer and the session prompt queue. The session
/// owns the queue (pending inbox items); the composer only asks which delivery
/// a submit should use and delegates edit confirmation while a queued prompt
/// is loaded in the editor.
#[derive(Clone)]
pub struct ComposerQueue {
    pub count: QueueCountAccessor,
    pub undoing: QueueBoolAccessor,
    /// Delivery a plain submit uses right now.
    pub delivery: QueueDeliveryAccessor,
    /// Delivery offered on Mod+Enter and the toolbar hint button; `None` hides the hint.
    pub alternate: QueueAlternateAccessor,
    /// Inbox ID of the queued prompt currently loaded in the composer for editing.
    pub editing: QueueEditingAccessor,
    pub confirm_edit: QueueConfirmEditFn,
    pub cancel_edit: QueueCancelEditFn,
    /// Loads the first queued prompt into the composer. Returns `false` when the queue is empty.
    pub edit_first: QueueEditFirstFn,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn constructs_composer_controls_and_queue_contract() {
        let selected_agent = Arc::new(Mutex::new("build".to_owned()));
        let selected_agent_ref = Arc::clone(&selected_agent);

        let controls = ComposerControls {
            agents: ComposerAgentControls {
                available: vec![ComposerAgentInfo {
                    name: "build".to_owned(),
                    hidden: None,
                    mode: "primary".to_owned(),
                }],
                options: vec!["build".to_owned()],
                color: Arc::new(|_| "var(--agent-build)".to_owned()),
                current: "build".to_owned(),
                visible: true,
                select: Arc::new(move |next| {
                    if let Some(name) = next {
                        *selected_agent_ref.lock().unwrap() = name.to_owned();
                    }
                }),
            },
            model: ComposerModelControls {
                selection: ComposerModelSelection {
                    ready: Arc::new(|| true),
                    current: Arc::new(|| {
                        Some(ComposerSelectedModel {
                            id: "claude-4".to_owned(),
                            provider_id: "anthropic".to_owned(),
                            connection: None,
                            capabilities: ModelCapabilities {
                                input: ModelInputCapabilities {
                                    image: true,
                                    pdf: true,
                                },
                            },
                        })
                    }),
                    variant: ComposerVariantSelection {
                        current: Arc::new(|| Some("high".to_owned())),
                        list: Arc::new(|| vec!["high".to_owned()]),
                        set: Arc::new(|_| {}),
                    },
                    track_session_commit: None,
                },
                paid: true,
                loading: false,
            },
        };

        (controls.agents.select)(Some("plan"));
        assert_eq!(*selected_agent.lock().unwrap(), "plan");
        assert_eq!(
            (controls.model.selection.current)()
                .unwrap()
                .capabilities
                .input,
            ModelInputCapabilities {
                image: true,
                pdf: true,
            }
        );

        let confirmed = Arc::new(Mutex::new(None::<ComposerDelivery>));
        let confirmed_ref = Arc::clone(&confirmed);
        let queue = ComposerQueue {
            count: Arc::new(|| 1),
            undoing: Arc::new(|| false),
            delivery: Arc::new(|| ComposerDelivery::Queue),
            alternate: Arc::new(|| Some(ComposerDelivery::Steer)),
            editing: Arc::new(|| Some("inbox-1".to_owned())),
            confirm_edit: Arc::new(move |d| *confirmed_ref.lock().unwrap() = Some(d)),
            cancel_edit: Arc::new(|| {}),
            edit_first: Arc::new(|| true),
        };

        assert_eq!((queue.count)(), 1);
        assert_eq!((queue.delivery)(), ComposerDelivery::Queue);
        assert_eq!((queue.alternate)(), Some(ComposerDelivery::Steer));
        assert_eq!((queue.editing)().as_deref(), Some("inbox-1"));
        (queue.confirm_edit)(ComposerDelivery::Steer);
        assert_eq!(*confirmed.lock().unwrap(), Some(ComposerDelivery::Steer));
        assert!((queue.edit_first)());
    }
}
