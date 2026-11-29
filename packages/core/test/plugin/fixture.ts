import { Agent } from "@opencode/core/agent"
import { AISDK } from "@opencode/core/aisdk"
import { Command } from "@opencode/core/command"
import { Config } from "@opencode/core/config"
import { Credential } from "@opencode/core/credential"
import { ExecutionCapability } from "@opencode/core/execution-capability"
import { Database } from "@opencode/core/database/database"
import { LayerNodePlatform } from "@opencode/util/effect/app-node-platform"
import { AppProcess } from "@opencode/util/process"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Bus } from "@opencode/core/bus"
import { FileSystem } from "@opencode/core/filesystem"
import { FSUtil } from "@opencode/util/fs-util"
import { HookRuntime } from "@opencode/core/hook"
import { Form } from "@opencode/core/form"
import { Generate } from "@opencode/core/generate"
import { Integration } from "@opencode/core/integration"
import { InstructionDiscovery } from "@opencode/core/instruction-discovery"
import { KV } from "@opencode/core/kv"
import { Location } from "@opencode/core/location"
import { ManagedPolicy } from "@opencode/core/managed-policy"
import { Mcp } from "@opencode/core/mcp/index"
import { Model } from "@opencode/core/model"
import { ModelsDev } from "@opencode/core/models-dev"
import { Npm } from "@opencode/util/npm"
import { Plugin } from "@opencode/core/plugin"
import { PluginHooks } from "@opencode/core/plugin/hooks"
import { Provider } from "@opencode/core/provider"
import { ProviderRemove } from "@opencode/core/provider-removal"
import { Session } from "@opencode/core/session"
import { SubagentJob } from "@opencode/core/session/subagent-job"
import { FileAccess } from "@opencode/core/file-access"
import { SessionStore } from "@opencode/core/session/store"
import { PersistentPty } from "@opencode/core/persistent-pty"
import { LocationServiceMap } from "@opencode/core/location-service-map"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Permission } from "@opencode/core/permission"
import { Reference } from "@opencode/core/reference"
import { Rpc } from "@opencode/core/rpc"
import { Skill } from "@opencode/core/skill"
import { SkillDiscovery } from "@opencode/core/skill/discovery"
import { Watcher } from "@opencode/core/filesystem/watcher"
import { Tool } from "@opencode/core/tool"
import { Vault } from "@opencode/core/vault/vault"
import { Vcs } from "@opencode/core/vcs"
import { WebSearch } from "@opencode/core/websearch"
import { Worktree } from "@opencode/core/worktree"
import { WorktreeStrategies } from "@opencode/core/worktree/strategies"
import { Effect, Layer } from "effect"
import type { HttpClient } from "effect/unstable/http"
import { tempLocationLayer } from "../fixture/location"
import { emptyMcpLayer } from "../fixture/mcp"
import { offlineModels } from "../fixture/models"

const npmLayer = Layer.succeed(
  Npm.Service,
  Npm.Service.of({
    add: (name) => Effect.succeed({ directory: "", name }),
    resolve: (name) => Effect.succeed({ directory: "", name }),
    check: () => Effect.succeed(false),
    update: (name) => Effect.succeed({ directory: "", name }),
    which: () => Effect.undefined,
  }),
)

const generateLayer = Layer.succeed(Generate.Service, Generate.Service.of({ text: () => Effect.succeed("") }))

const permissionLayer = Layer.succeed(
  Permission.Service,
  Permission.Service.of({
    close: Effect.void,
    evaluate: () => Effect.succeed("ask"),
    explicit: () => Effect.succeed(false),
    ask: (input) => Effect.succeed({ id: input.id ?? Permission.ID.create(), effect: "ask" }),
    assert: () => Effect.void,
    decide: () => Effect.succeed("allow"),
    reply: () => Effect.void,
    get: () => Effect.succeed(undefined),
    forSession: () => Effect.succeed([]),
    list: () => Effect.succeed([]),
  }),
)

export const makePluginTestLayer = (permission = permissionLayer, httpClient?: Layer.Layer<HttpClient.HttpClient>) =>
  AppNodeBuilder.build(
    LayerNode.group([
      AppProcess.node,
      FileSystem.node,
      FileAccess.node,
      FSUtil.node,
      Location.node,
      Npm.node,
      Credential.node,
      ExecutionCapability.node,
      Database.node,
      Bus.node,
      Form.node,
      Generate.node,
      LayerNodePlatform.httpClient,
      Plugin.node,
      Agent.node,
      AISDK.node,
      Provider.node,
      ProviderRemove.node,
      Model.node,
      ModelsDev.node,
      Command.node,
      Config.node,
      Integration.node,
      InstructionDiscovery.node,
      KV.node,
      ManagedPolicy.node,
      Mcp.node,
      Session.node,
      SubagentJob.node,
      SessionStore.node,
      PersistentPty.node,
      LocationServiceMap.node,
      Permission.node,
      PluginHooks.node,
      HookRuntime.node,
      Reference.node,
      Rpc.node,
      Skill.node,
      SkillDiscovery.node,
      Tool.node,
      Vault.node,
      Vcs.node,
      Watcher.node,
      WebSearch.node,
      Worktree.node,
      WorktreeStrategies.node,
    ]),
    [
      Location.node.replace(tempLocationLayer),
      Npm.node.replace(npmLayer),
      Config.node.replace(Config.testLayer()),
      Mcp.node.replace(emptyMcpLayer),
      offlineModels,
      Generate.node.replace(generateLayer),
      Permission.node.replace(permission),
      ...(httpClient ? [LayerNodePlatform.httpClient.replace(httpClient)] : []),
    ],
  )

export const PluginTestLayer = makePluginTestLayer()
