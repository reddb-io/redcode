/// All 12 Central `Agents` views (`packages/app/src/shell/navigation/agents-menu-model.ts`).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
pub enum AgentsView {
    #[default]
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

impl AgentsView {
    pub const ALL: [Self; 12] = [
        Self::Sessions,
        Self::Tasks,
        Self::Automations,
        Self::Inbox,
        Self::Harness,
        Self::Usage,
        Self::ProjectEnvironments,
        Self::Environments,
        Self::Worktrees,
        Self::Servers,
        Self::Hosts,
        Self::Memory,
    ];

    pub fn id(self) -> &'static str {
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

    pub fn label(self) -> &'static str {
        match self {
            Self::Sessions => "Sessions Fleet",
            Self::Tasks => "Tasks & Integration",
            Self::Automations => "Automations",
            Self::Inbox => "Unified Inbox",
            Self::Harness => "Harnesses (ACP)",
            Self::Usage => "Usage & Cost",
            Self::ProjectEnvironments => "Project Envs",
            Self::Environments => "Worker Envs",
            Self::Worktrees => "Git Worktrees",
            Self::Servers => "Workers & Batches",
            Self::Hosts => "Host Resources",
            Self::Memory => "Memory Captures",
        }
    }
}
