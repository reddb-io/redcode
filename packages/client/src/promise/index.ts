import type { OpenCode } from "./client.js"

export * from "./generated/index.js"
export { OpenCode } from "./client.js"
export { unansweredPrompt } from "./unanswered-prompt.js"
export { readTaskAnswer, taskReview, type AnswerPage, type AnswerRef, type ReviewRow } from "./task-review.js"
export { Harness } from "@opencode/schema/harness"
export { AgentTools } from "@opencode/schema/agent-tools"
export { UsageReporter } from "@opencode/schema/usage-reporter"
export { WorkerEnvironment } from "@opencode/schema/worker-environment"
export { ProjectEnvironment } from "@opencode/schema/project-environment"
export type {
  AgentApi,
  CommandApi,
  ConfigApi,
  EventApi,
  IntegrationApi,
  ModelApi,
  PluginApi,
  ProviderApi,
  ReferenceApi,
  RpcApi,
  RpcCallOptions,
  RpcClient,
  RpcEventPayload,
  WebSearchApi,
  SessionApi,
  SkillApi,
} from "./api.js"
export type { EventSubscribeOutput as OpenCodeEvent } from "./generated/types.js"
export type {
  MediaFileAttachment as PromptMediaFileAttachment,
  Attachment as PromptAttachment,
} from "@opencode/schema/prompt"
export type OpenCodeClient = ReturnType<typeof OpenCode.make>
export { RemoteAccess } from "@opencode/schema/remote-access"
export { CostAssessment } from "@opencode/schema/cost-assessment"
