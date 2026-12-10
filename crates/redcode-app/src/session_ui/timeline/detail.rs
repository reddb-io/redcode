//! 1:1 port of `packages/session-ui/src/timeline/detail.ts`.

use crate::schema::session_message::{AssistantContent, Compaction, Info};
use crate::session_ui::message::current_tool_state::shell_result_failed;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelineCategory {
    Shell,
    Edit,
    Thinking,
    Subagents,
    Notices,
    Tools,
}

pub const TIMELINE_CATEGORIES: [TimelineCategory; 6] = [
    TimelineCategory::Shell,
    TimelineCategory::Edit,
    TimelineCategory::Thinking,
    TimelineCategory::Subagents,
    TimelineCategory::Notices,
    TimelineCategory::Tools,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelinePlacement {
    Separate,
    Grouped,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimelineExpansion {
    Collapsed,
    Expanded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineActivitySetting {
    pub placement: TimelinePlacement,
    pub details: TimelineExpansion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelinePlacementSetting {
    pub placement: TimelinePlacement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineDetail {
    pub shell: TimelineActivitySetting,
    pub edit: TimelineActivitySetting,
    pub thinking: TimelineActivitySetting,
    pub subagents: TimelinePlacementSetting,
    pub notices: TimelinePlacementSetting,
    pub tools: TimelinePlacementSetting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimelinePreset {
    pub id: &'static str,
    pub value: TimelineDetail,
}

pub const TIMELINE_PRESETS: [TimelinePreset; 5] = [
    TimelinePreset {
        id: "everything",
        value: TimelineDetail {
            shell: TimelineActivitySetting {
                placement: TimelinePlacement::Separate,
                details: TimelineExpansion::Expanded,
            },
            edit: TimelineActivitySetting {
                placement: TimelinePlacement::Separate,
                details: TimelineExpansion::Expanded,
            },
            thinking: TimelineActivitySetting {
                placement: TimelinePlacement::Separate,
                details: TimelineExpansion::Expanded,
            },
            subagents: TimelinePlacementSetting {
                placement: TimelinePlacement::Separate,
            },
            notices: TimelinePlacementSetting {
                placement: TimelinePlacement::Separate,
            },
            tools: TimelinePlacementSetting {
                placement: TimelinePlacement::Separate,
            },
        },
    },
    TimelinePreset {
        id: "detailed",
        value: TimelineDetail {
            shell: TimelineActivitySetting {
                placement: TimelinePlacement::Separate,
                details: TimelineExpansion::Expanded,
            },
            edit: TimelineActivitySetting {
                placement: TimelinePlacement::Separate,
                details: TimelineExpansion::Expanded,
            },
            thinking: TimelineActivitySetting {
                placement: TimelinePlacement::Grouped,
                details: TimelineExpansion::Collapsed,
            },
            subagents: TimelinePlacementSetting {
                placement: TimelinePlacement::Separate,
            },
            notices: TimelinePlacementSetting {
                placement: TimelinePlacement::Grouped,
            },
            tools: TimelinePlacementSetting {
                placement: TimelinePlacement::Grouped,
            },
        },
    },
    TimelinePreset {
        id: "compact",
        value: TimelineDetail {
            shell: TimelineActivitySetting {
                placement: TimelinePlacement::Grouped,
                details: TimelineExpansion::Collapsed,
            },
            edit: TimelineActivitySetting {
                placement: TimelinePlacement::Grouped,
                details: TimelineExpansion::Collapsed,
            },
            thinking: TimelineActivitySetting {
                placement: TimelinePlacement::Grouped,
                details: TimelineExpansion::Collapsed,
            },
            subagents: TimelinePlacementSetting {
                placement: TimelinePlacement::Grouped,
            },
            notices: TimelinePlacementSetting {
                placement: TimelinePlacement::Grouped,
            },
            tools: TimelinePlacementSetting {
                placement: TimelinePlacement::Grouped,
            },
        },
    },
    TimelinePreset {
        id: "quiet",
        value: TimelineDetail {
            shell: TimelineActivitySetting {
                placement: TimelinePlacement::Hidden,
                details: TimelineExpansion::Collapsed,
            },
            edit: TimelineActivitySetting {
                placement: TimelinePlacement::Grouped,
                details: TimelineExpansion::Collapsed,
            },
            thinking: TimelineActivitySetting {
                placement: TimelinePlacement::Hidden,
                details: TimelineExpansion::Collapsed,
            },
            subagents: TimelinePlacementSetting {
                placement: TimelinePlacement::Grouped,
            },
            notices: TimelinePlacementSetting {
                placement: TimelinePlacement::Hidden,
            },
            tools: TimelinePlacementSetting {
                placement: TimelinePlacement::Hidden,
            },
        },
    },
    TimelinePreset {
        id: "text-only",
        value: TimelineDetail {
            shell: TimelineActivitySetting {
                placement: TimelinePlacement::Hidden,
                details: TimelineExpansion::Collapsed,
            },
            edit: TimelineActivitySetting {
                placement: TimelinePlacement::Hidden,
                details: TimelineExpansion::Collapsed,
            },
            thinking: TimelineActivitySetting {
                placement: TimelinePlacement::Hidden,
                details: TimelineExpansion::Collapsed,
            },
            subagents: TimelinePlacementSetting {
                placement: TimelinePlacement::Hidden,
            },
            notices: TimelinePlacementSetting {
                placement: TimelinePlacement::Hidden,
            },
            tools: TimelinePlacementSetting {
                placement: TimelinePlacement::Hidden,
            },
        },
    },
];

fn activity_matches(current: TimelineActivitySetting, expected: TimelineActivitySetting) -> bool {
    current.placement == expected.placement
        && (current.placement == TimelinePlacement::Hidden || current.details == expected.details)
}

pub fn timeline_preset(value: &TimelineDetail) -> Option<&'static TimelinePreset> {
    TIMELINE_PRESETS.iter().find(|preset| {
        activity_matches(value.shell, preset.value.shell)
            && activity_matches(value.edit, preset.value.edit)
            && activity_matches(value.thinking, preset.value.thinking)
            && value.subagents.placement == preset.value.subagents.placement
            && value.notices.placement == preset.value.notices.placement
            && value.tools.placement == preset.value.tools.placement
    })
}

pub fn timeline_category(content: &AssistantContent) -> Option<TimelineCategory> {
    match content {
        AssistantContent::Text(_) => None,
        AssistantContent::Reasoning(_) => Some(TimelineCategory::Thinking),
        AssistantContent::Tool(tool) => match tool.name.as_str() {
            "shell" | "execute" | "bash" => Some(TimelineCategory::Shell),
            "edit" | "write" | "patch" | "apply_patch" => Some(TimelineCategory::Edit),
            "subagent" | "task" => Some(TimelineCategory::Subagents),
            _ => Some(TimelineCategory::Tools),
        },
    }
}

pub fn timeline_notice_required(message: &Info) -> bool {
    match message {
        Info::Compaction(compaction) => !matches!(compaction.as_ref(), Compaction::Completed(_)),
        Info::Synthetic(synthetic) => {
            let Some(ref metadata) = synthetic.metadata else {
                return false;
            };
            metadata.get("state").and_then(Value::as_str) == Some("error")
                || (metadata.get("source").and_then(Value::as_str) == Some("shell")
                    && metadata.get("state").and_then(Value::as_str) == Some("completed")
                    && shell_result_failed(metadata))
        }
        _ => false,
    }
}
