export const AGENT_GROUPS = [
  { label: "agents.group.execution", views: ["sessions", "tasks", "automations", "inbox", "harness", "usage"] },
  { label: "agents.group.workspaces", views: ["project-environments", "environments", "worktrees"] },
  { label: "agents.group.infrastructure", views: ["servers", "hosts", "memory"] },
] as const
export const AGENT_VIEWS = AGENT_GROUPS.flatMap((group) => [...group.views])
export type AgentView = (typeof AGENT_VIEWS)[number]
export const AGENT_LABELS = {
  sessions: "agents.sessions",
  tasks: "agentTasks.title",
  automations: "agents.automations.title",
  inbox: "agents.inbox.title",
  harness: "executors.title",
  usage: "usage.title",
  servers: "infrastructure.title",
  "project-environments": "projectEnvironments.title",
  environments: "environments.title",
  worktrees: "agentWorktrees.title",
  hosts: "agents.hosts.title",
  memory: "agents.memory.title",
} as const
