export * as PluginInternal from "./internal.js"

import { LLMClient } from "@opencode/ai"
import type { Plugin } from "@opencode/plugin/effect/plugin"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { httpClient } from "@opencode/util/effect/app-node-platform"
import { AppProcess } from "@opencode/util/process"
import { Context, Effect, Scope } from "effect"
import { HttpClient } from "effect/unstable/http"
import { Agent } from "../agent.js"
import { AgentTools } from "../agent-tools.js"
import { ExecutionCapability } from "../execution-capability.js"
import { AgentToolsPlugin } from "./agent-tools.js"
import { Model } from "../model.js"
import { Provider } from "../provider.js"
import { Command } from "../command.js"
import { HookRuntime } from "../hook.js"
import { Config } from "../config.js"
import { Credential } from "../credential.js"
import { llmClient } from "../effect/app-node-platform.js"
import { ConfigAgentPlugin } from "../config/plugin/agent.js"
import { ConfigCommandPlugin } from "../config/plugin/command.js"
import { ConfigCompactionPlugin } from "../config/plugin/compaction.js"
import { ConfigFormatterPlugin } from "../config/plugin/formatter.js"
import { ConfigImagePlugin } from "../config/plugin/image.js"
import { ConfigInstructionPlugin } from "../config/plugin/instruction.js"
import { ConfigLocationWatcherPlugin } from "../config/plugin/location-watcher.js"
import { ConfigMcpPlugin } from "../config/plugin/mcp.js"
import { ConfigProviderPlugin } from "../config/plugin/provider.js"
import { OpenAICompatibleCatalogPlugin } from "./provider/openai-compatible-catalog.js"
import { ConfigPolicyPlugin } from "../config/plugin/policy.js"
import { ConfigReferencePlugin } from "../config/plugin/reference.js"
import { ConfigShellPlugin } from "../config/plugin/shell.js"
import { ConfigSnapshotPlugin } from "../config/plugin/snapshot.js"
import { ConfigSkillPlugin } from "../config/plugin/skill.js"
import { ConfigCompatibilityPlugin } from "../config/plugin/compatibility.js"
import { ConfigToolOutputPlugin } from "../config/plugin/tool-output.js"
import { ConfigWebSearchPlugin } from "../config/plugin/websearch.js"
import { ConfigWorktreePlugin } from "../config/plugin/worktree.js"
import { Worktree } from "../worktree.js"
import { WorktreeStrategies } from "../worktree/strategies.js"
import { Bus } from "../bus.js"
import { Environment } from "../environment/index.js"
import { FileAccess } from "../file-access.js"
import { FileMutation } from "../file-mutation.js"
import { Formatter } from "../formatter.js"
import { Form } from "../form.js"
import { FileSystem } from "../filesystem.js"
import { LocationWatcherPolicy } from "../filesystem/location-watcher-policy.js"
import { FSUtil } from "@opencode/util/fs-util"
import { Global } from "@opencode/util/global"
import { Git } from "../git.js"
import { Image } from "../image.js"
import { InstructionDiscovery } from "../instruction-discovery.js"
import { Integration } from "../integration.js"
import { Intelligence } from "../intelligence.js"
import { Job } from "../job.js"
import { KV } from "../kv.js"
import { Location } from "../location.js"
import { LSP } from "../lsp/lsp.js"
import { MonitorRuntime } from "../monitor.js"
import { ManagedPolicy } from "../managed-policy.js"
import { ModelsDev } from "../models-dev.js"
import { Mcp } from "../mcp/index.js"
import { Npm } from "@opencode/util/npm"
import { Permission } from "../permission.js"
import { PermissionSaved } from "../permission/saved.js"
import { Reference } from "../reference.js"
import { WebSearch } from "../websearch.js"
import { Ripgrep } from "../ripgrep.js"
import { Session } from "../session.js"
import { SessionStore } from "../session/store.js"
import { SessionGoal } from "../session/goal.js"
import { SessionPlan } from "../session/plan.js"
import { SessionGoalCompletion } from "../session/goal-completion.js"
import { SessionTaskFacts } from "../session/task-facts.js"
import { SessionTaskAssignments } from "../session/task-assignments.js"
import { SessionTaskContext } from "../session/task-context.js"
import { SessionTodoStore } from "../session/todo-store.js"
import { SessionCompaction } from "../session/compaction.js"
import { SessionInstructions } from "../session/instructions.js"
import { SubagentJob } from "../session/subagent-job.js"
import { Shell } from "../shell.js"
import { ShellSelect } from "../shell/select.js"
import { Snapshot } from "../snapshot.js"
import { Skill } from "../skill.js"
import { SkillDiscovery } from "../skill/discovery.js"
import { Watcher } from "../filesystem/watcher.js"
import { PatchTool } from "../tool/plugin/patch.js"
import { EditTool } from "../tool/plugin/edit.js"
import { GlobTool } from "../tool/plugin/glob.js"
import { GoalTool } from "../tool/plugin/goal.js"
import { GrepTool } from "../tool/plugin/grep.js"
import { LSPTool } from "../tool/plugin/lsp.js"
import { McpResourceTools } from "../tool/plugin/mcp-resource.js"
import { McpAppPlugin } from "../tool/plugin/mcp-app.js"
import { MonitorTool } from "../tool/plugin/monitor.js"
import { OpenCodeTools } from "../tool/plugin/opencode.js"
import { FormTool } from "../tool/plugin/form.js"
import { PresentViewTool } from "../tool/plugin/present-view.js"
import { CheckpointTool } from "../tool/plugin/checkpoint.js"
import { QuestionTool } from "../tool/plugin/question.js"
import { VaultRequestTool } from "../tool/plugin/vault-request.js"
import { ReadToolFileSystem } from "../tool/read-filesystem.js"
import { ReadTool } from "../tool/plugin/read.js"
import { ShellTool } from "../tool/plugin/shell.js"
import { SessionHistoryTool } from "../tool/plugin/session-history.js"
import { SessionTaskReconciliation } from "../session/task-reconciliation.js"
import { TaskReconcileTool } from "../tool/plugin/task-reconcile.js"
import { TodoTool } from "../tool/plugin/todo.js"
import { SkillTool } from "../tool/plugin/skill.js"
import { SubagentTool } from "../tool/plugin/subagent.js"
import { ExternalDelegationTool } from "../tool/plugin/external-delegation.js"
import { SessionArtifactTool } from "../tool/plugin/session-artifact.js"
import { ExternalDelegation } from "../external-delegation.js"
import { Tool } from "../tool.js"
import { ToolOutput } from "../tool-output.js"
import { WebFetchTool } from "../tool/plugin/webfetch.js"
import { WebSearchTool } from "../tool/plugin/websearch.js"
import { WellKnown } from "../wellknown.js"
import { WriteTool } from "../tool/plugin/write.js"
import { CopyTool } from "../tool/plugin/copy.js"
import { OpenTool } from "../tool/plugin/open.js"
import { Vault } from "../vault/vault.js"
import { VaultPlugin } from "./vault.js"
import { AgentPlugin } from "./agent.js"
import BrowserPlugin from "@opencode/plugin-browser"
import { BrowserTunnelHost } from "@opencode/plugin-browser/tunnel-host"
import { BrowserTunnelGateway } from "../browser-tunnel.js"
import { CommandPlugin } from "./command.js"
import { IdentityPlugin } from "./identity.js"
import { PlanPlugin } from "./plan.js"
import { DesignPlugin } from "./design.js"
import { QuestionPlugin } from "./question.js"
import { CreatorPlugin } from "./creator.js"
import { ReviewPlugin } from "./review.js"
import { ModelSuggestionPlugin } from "./model-suggestion.js"
import { ModelsDevPlugin } from "./models-dev.js"
import { McpCodeModeDefaultsPlugin } from "./mcp-codemode-defaults.js"
import { ProviderPlugins } from "./provider.js"
import { OpencodePlugin } from "./provider/opencode.js"
import { WebSearchPlugins } from "./websearch/index.js"
import { SkillPlugin } from "./skill.js"
import { VcsHgPlugin } from "./vcs/hg.js"
import { DesignReadTool } from "../tool/plugin/design-read.js"
import { DesignDetectTool } from "../tool/plugin/design-detect.js"
import { DesignDocumentToolPlugin } from "../tool/plugin/design-document.js"
import { DesignPreviewTool } from "../tool/plugin/design-preview.js"
import { DesignLinkTool } from "../tool/plugin/design-link.js"
import { DesignAssetTool } from "../tool/plugin/design-asset.js"
import { DesignRenderTool } from "../tool/plugin/design-render.js"
import { DesignPlaybookTool } from "../tool/plugin/design-playbook.js"
import { DesignExitTool } from "../tool/plugin/design-exit.js"
import { CreatorComponentTool } from "../tool/plugin/creator-component.js"
import { DesignCollaborationTool } from "../tool/plugin/design-collaboration.js"
import { DesignMediaTool } from "../tool/plugin/design-media.js"
import { PlanExitTool } from "../tool/plugin/plan-exit.js"
import { WorktreePrepareTool } from "../tool/plugin/worktree-prepare.js"
import { DesignStore } from "../design/store.js"
import { CreatorComponents } from "../creator/component.js"
import { DesignRenderer } from "../design/renderer.js"
import { DesignAppConnection } from "../design/app-connection.js"
import { Database } from "../database/database.js"
import { SessionExecution } from "../session/execution.js"
import { ToolInputRepairPlugin } from "./tool-input-repair.js"
import { OptimizePlugin } from "./optimize.js"
import { VcsGitPlugin } from "./vcs/git.js"
import { VerbosityPlugin } from "./verbosity.js"
import { WarmingPlugin } from "./warming.js"
import { WellKnownPlugin } from "../wellknown/plugin.js"

const services = [
  BrowserTunnelGateway.Service,
  Agent.Service,
  AgentTools.Service,
  ExecutionCapability.Service,
  AppProcess.Service,
  Provider.Service,
  Model.Service,
  Command.Service,
  Config.Service,
  HookRuntime.Service,
  Credential.Service,
  DesignStore.Service,
  CreatorComponents.Service,
  DesignRenderer.Service,
  DesignAppConnection.Service,
  Database.Service,
  Bus.Service,
  Environment.Service,
  FileAccess.Service,
  FileMutation.Service,
  Formatter.Service,
  LocationWatcherPolicy.Service,
  FileSystem.Service,
  FSUtil.Service,
  Git.Service,
  Global.Service,
  HttpClient.HttpClient,
  Image.Service,
  InstructionDiscovery.Service,
  Integration.Service,
  Intelligence.Service,
  Job.Service,
  KV.Service,
  LLMClient.Service,
  Location.Service,
  LSP.Service,
  MonitorRuntime.Service,
  ManagedPolicy.Service,
  ModelsDev.Service,
  Mcp.Service,
  Npm.Service,
  Permission.Service,
  PermissionSaved.Service,
  Form.Service,
  ReadToolFileSystem.Service,
  Reference.Service,
  WebSearch.Service,
  Ripgrep.Service,
  Session.Service,
  SessionExecution.Service,
  SessionStore.Service,
  SessionGoal.Service,
  SessionPlan.Service,
  SessionGoalCompletion.Service,
  SessionTaskFacts.Service,
  SessionTodoStore.Service,
  SessionTaskReconciliation.Service,
  SessionTaskAssignments.Service,
  SessionTaskContext.Service,
  SessionCompaction.Service,
  SessionInstructions.Service,
  SubagentJob.Service,
  ExternalDelegation.Service,
  Shell.Service,
  ShellSelect.Service,
  Snapshot.Service,
  Skill.Service,
  SkillDiscovery.Service,
  Tool.Service,
  ToolOutput.Service,
  Vault.Service,
  Watcher.Service,
  WellKnown.Service,
  Worktree.Service,
  WorktreeStrategies.Service,
] as const

export type Requirements = Context.Service.Identifier<(typeof services)[number]>

export const requirements = LayerNode.group([
  BrowserTunnelGateway.node,
  Agent.node,
  AgentTools.node,
  ExecutionCapability.node,
  AppProcess.node,
  Provider.node,
  Model.node,
  Command.node,
  Config.node,
  HookRuntime.node,
  Credential.node,
  DesignStore.node,
  CreatorComponents.node,
  DesignRenderer.node,
  DesignAppConnection.node,
  Database.node,
  Bus.node,
  Environment.node,
  FileAccess.node,
  FileMutation.node,
  Formatter.node,
  LocationWatcherPolicy.node,
  FileSystem.node,
  FSUtil.node,
  Git.node,
  Global.node,
  httpClient,
  Image.node,
  InstructionDiscovery.node,
  Integration.node,
  Intelligence.node,
  Job.node,
  KV.node,
  llmClient,
  Location.node,
  LSP.node,
  MonitorRuntime.node,
  ManagedPolicy.node,
  ModelsDev.node,
  Mcp.node,
  Npm.node,
  Permission.node,
  PermissionSaved.node,
  Form.node,
  ReadToolFileSystem.node,
  Reference.node,
  WebSearch.node,
  Ripgrep.node,
  Session.node,
  SessionExecution.node,
  SessionStore.node,
  SessionGoal.node,
  SessionPlan.node,
  SessionGoalCompletion.node,
  SessionTaskFacts.node,
  SessionTodoStore.node,
  SessionTaskReconciliation.node,
  SessionTaskAssignments.node,
  SessionTaskContext.node,
  SessionCompaction.node,
  SessionInstructions.node,
  SubagentJob.node,
  ExternalDelegation.node,
  Shell.node,
  ShellSelect.node,
  Snapshot.node,
  Skill.node,
  SkillDiscovery.node,
  Tool.node,
  ToolOutput.node,
  Vault.node,
  Watcher.node,
  WellKnown.node,
  Worktree.node,
  WorktreeStrategies.node,
])

export type InternalPlugin = Plugin<Requirements | Scope.Scope>

const pre = [
  ToolInputRepairPlugin.Plugin,
  ConfigWorktreePlugin.Plugin,
  ConfigMcpPlugin.Plugin,
  McpCodeModeDefaultsPlugin.Plugin,
  WellKnownPlugin.Plugin,
  VcsGitPlugin.Plugin,
  // Agent insertion order determines the visible TUI cycle after the default Build agent.
  AgentPlugin.Plugin,
  PlanPlugin.Plugin,
  DesignPlugin.Plugin,
  QuestionPlugin.Plugin,
  CreatorPlugin.Plugin,
  ReviewPlugin.Plugin,
  ModelSuggestionPlugin.Plugin,
  CommandPlugin.Plugin,
  SkillPlugin.Plugin,
  AgentToolsPlugin.Plugin,
  VcsHgPlugin.Plugin,
  ModelsDevPlugin,
  ...ProviderPlugins,
  ...WebSearchPlugins,
  PatchTool.Plugin,
  // Render model prompts after the patch plugin selects the available editing tools.
  ...OptimizePlugin.Plugins,
  VerbosityPlugin.Plugin,
  IdentityPlugin.Plugin,
  EditTool.Plugin,
  GlobTool.Plugin,
  GoalTool.Plugin,
  GrepTool.Plugin,
  LSPTool.Plugin,
  OpenCodeTools.Plugin,
  McpResourceTools.Plugin,
  McpAppPlugin,
  MonitorTool.Plugin,
  QuestionTool.Plugin,
  FormTool.Plugin,
  PresentViewTool.Plugin,
  CheckpointTool.Plugin,
  VaultRequestTool.Plugin,
  DesignReadTool.Plugin,
  DesignDetectTool.Plugin,
  DesignDocumentToolPlugin.Plugin,
  DesignPreviewTool.Plugin,
  DesignLinkTool.Plugin,
  DesignAssetTool.Plugin,
  DesignRenderTool.Plugin,
  DesignPlaybookTool.Plugin,
  DesignExitTool.Plugin,
  CreatorComponentTool.Plugin,
  DesignCollaborationTool.Plugin,
  DesignMediaTool.Plugin,
  PlanExitTool.Plugin,
  WorktreePrepareTool.Plugin,
  ReadTool.Plugin,
  ShellTool.Plugin,
  SessionHistoryTool.Plugin,
  TodoTool.Plugin,
  TaskReconcileTool.Plugin,
  SkillTool.Plugin,
  SubagentTool.Plugin,
  ExternalDelegationTool.Plugin,
  SessionArtifactTool.Plugin,
  WebFetchTool.Plugin,
  WebSearchTool.Plugin,
  WriteTool.Plugin,
  CopyTool.Plugin,
  OpenTool.Plugin,
  WarmingPlugin.Plugin,
  VaultPlugin.Plugin,
] as const satisfies readonly InternalPlugin[]

const post = [
  ConfigInstructionPlugin.Plugin,
  ConfigReferencePlugin.Plugin,
  ConfigAgentPlugin.Plugin,
  BrowserPlugin,
  ConfigCommandPlugin.Plugin,
  ConfigCompactionPlugin.Plugin,
  ConfigFormatterPlugin.Plugin,
  ConfigImagePlugin.Plugin,
  ConfigLocationWatcherPlugin.Plugin,
  ConfigShellPlugin.Plugin,
  ConfigSnapshotPlugin.Plugin,
  ConfigToolOutputPlugin.Plugin,
  ConfigCompatibilityPlugin.Plugin,
  ConfigSkillPlugin.Plugin,
  ConfigProviderPlugin.Plugin,
  OpenAICompatibleCatalogPlugin,
  ConfigWebSearchPlugin.Plugin,
  ConfigPolicyPlugin.Plugin,
] as const satisfies readonly InternalPlugin[]

// Repository config must not switch off policy enforcement or the Console connection that delivers
// organization statements, so plugin remove operations skip these IDs.
export const guarded: ReadonlySet<string> = new Set([OpencodePlugin.id, ConfigPolicyPlugin.Plugin.id])

export const list = Effect.fn("PluginInternal.list")(function* () {
  // Capture only services; activation supplies the child Scope and batching context.
  const context = Context.pick(...services)(yield* Effect.context<Requirements>())
  const browserContext = Context.add(
    context,
    BrowserTunnelHost.Reference,
    Context.get(context, BrowserTunnelGateway.Service).host,
  )
  const resolve = (plugins: readonly InternalPlugin[]) =>
    plugins.map(
      (plugin): Plugin => ({
        id: plugin.id,
        effect: (host) =>
          plugin.effect(host).pipe(Effect.provide(plugin.id === BrowserPlugin.id ? browserContext : context)),
      }),
    )
  return {
    pre: resolve(pre),
    post: resolve(post),
  }
})
