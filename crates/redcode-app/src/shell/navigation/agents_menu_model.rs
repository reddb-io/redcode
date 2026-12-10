//! 1:1 port of `packages/app/src/shell/navigation/agents-menu-model.ts`.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AgentView {
    Sessions,
    Tasks,
    Automations,
    Inbox,
    Harness,
    Usage,
    ProjectEnvironments,
    Environments,
    Worktrees,
    Servers,
    Hosts,
    Memory,
}

impl AgentView {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sessions => "sessions",
            Self::Tasks => "tasks",
            Self::Automations => "automations",
            Self::Inbox => "inbox",
            Self::Harness => "harness",
            Self::Usage => "usage",
            Self::ProjectEnvironments => "project-environments",
            Self::Environments => "environments",
            Self::Worktrees => "worktrees",
            Self::Servers => "servers",
            Self::Hosts => "hosts",
            Self::Memory => "memory",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AgentGroup {
    pub label: &'static str,
    pub views: &'static [AgentView],
}

pub const AGENT_GROUPS: [AgentGroup; 3] = [
    AgentGroup {
        label: "agents.group.execution",
        views: &[
            AgentView::Sessions,
            AgentView::Tasks,
            AgentView::Automations,
            AgentView::Inbox,
            AgentView::Harness,
            AgentView::Usage,
        ],
    },
    AgentGroup {
        label: "agents.group.workspaces",
        views: &[
            AgentView::ProjectEnvironments,
            AgentView::Environments,
            AgentView::Worktrees,
        ],
    },
    AgentGroup {
        label: "agents.group.infrastructure",
        views: &[AgentView::Servers, AgentView::Hosts, AgentView::Memory],
    },
];

pub const AGENT_VIEWS: [AgentView; 12] = [
    AgentView::Sessions,
    AgentView::Tasks,
    AgentView::Automations,
    AgentView::Inbox,
    AgentView::Harness,
    AgentView::Usage,
    AgentView::ProjectEnvironments,
    AgentView::Environments,
    AgentView::Worktrees,
    AgentView::Servers,
    AgentView::Hosts,
    AgentView::Memory,
];

pub const AGENT_LABELS: [(AgentView, &str); 12] = [
    (AgentView::Sessions, "agents.sessions"),
    (AgentView::Tasks, "agentTasks.title"),
    (AgentView::Automations, "agents.automations.title"),
    (AgentView::Inbox, "agents.inbox.title"),
    (AgentView::Harness, "executors.title"),
    (AgentView::Usage, "usage.title"),
    (AgentView::Servers, "infrastructure.title"),
    (AgentView::ProjectEnvironments, "projectEnvironments.title"),
    (AgentView::Environments, "environments.title"),
    (AgentView::Worktrees, "agentWorktrees.title"),
    (AgentView::Hosts, "agents.hosts.title"),
    (AgentView::Memory, "agents.memory.title"),
];

pub fn agent_label(view: AgentView) -> &'static str {
    AGENT_LABELS
        .iter()
        .find(|(v, _)| *v == view)
        .map(|(_, label)| *label)
        .unwrap_or("")
}
