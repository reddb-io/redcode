import { Harness } from "@opencode/schema/harness"
import { Capability } from "@opencode/schema/capability"
import { type Frame, type Wire } from "../harness-wire"
import { type AgentRuntimeEvent, type AgentRuntimeEventInput } from "./events"
import type { ComputerUseBridge } from "../harness-tools"

export type AgentRuntimeCapabilities = {
  backgroundWork: boolean
  // The decline itself carries the user's reason; otherwise the reason follows it as a steer.
  declineMessage: boolean
  fork: boolean
  interrupt: boolean
  mcpApps: boolean
  multipleThreadsPerRuntime: boolean
  resume: boolean
  resumeAfterRestart: boolean
  steer: boolean
}

export type AgentRuntimeOpen = {
  mcpServers?: Frame[]
  appVersion: string
  directory: string
  run: Harness.Run
  wire: Wire
  computerUse?: ComputerUseBridge
}

export type AgentRuntimePrompt = {
  prompt: { id: string; text: string; images?: readonly Harness.Image[] }
  run: Harness.Run
  threadEffort?: string
  steer: boolean
  turn: string
  wire: Wire
}

export type AgentRuntimeRequest = {
  frame: Frame
  request: Harness.Request
}

export type AgentRuntimeAdapter = {
  answer(input: { answer: Harness.Answer; item: AgentRuntimeRequest; wire: Wire }): void
  accepts(input: AgentRuntimeEventInput): boolean
  capabilities: AgentRuntimeCapabilities
  sessionCapabilities?(runID: string): Pick<AgentRuntimeCapabilities, "resume" | "resumeAfterRestart" | "steer">
  cleanup?(runID: string): void
  driver: Harness.Driver
  // The permission modes the provider can honor; others are refused when a run opens.
  permissionModes: readonly Harness.PermissionMode[]
  // Provider settings Redcode needs; a value the user already set in the environment wins.
  environment: Record<string, string>
  // Flags Redcode sets itself or that would change how it talks to the provider; an instance cannot add them.
  reservedArguments: readonly string[]
  events(input: AgentRuntimeEventInput): AgentRuntimeEvent[]
  installPackage: string
  initialize(input: AgentRuntimeOpen): Promise<void>
  interrupt(input: { run: Harness.Run; turn: string; wire: Wire }): Promise<void>
  launchArgs(run: Harness.Run): string[]
  open(input: AgentRuntimeOpen): Promise<{ nativeID?: string; effectiveModel?: string; threadEffort?: string }>
  prompt(input: AgentRuntimePrompt): Promise<{ turn?: string }>
}

export function harnessCapabilities(adapter: AgentRuntimeAdapter, runID?: string): Harness.Run["capabilities"] {
  const session = runID ? adapter.sessionCapabilities?.(runID) : undefined
  const capabilities = session ?? adapter.capabilities
  const version = Capability.Version.make(1)
  return {
    protocol: Capability.Protocol.make(1),
    features: {
      ...(adapter.capabilities.backgroundWork ? { [Harness.Feature.backgroundWork]: version } : {}),
      ...(adapter.capabilities.fork ? { [Harness.Feature.fork]: version } : {}),
      ...(adapter.capabilities.interrupt ? { [Harness.Feature.interrupt]: version } : {}),
      ...(adapter.capabilities.mcpApps ? { [Harness.Feature.mcpApps]: version } : {}),
      ...(adapter.capabilities.multipleThreadsPerRuntime
        ? { [Harness.Feature.multipleThreadsPerRuntime]: version }
        : {}),
      ...(capabilities.resume ? { [Harness.Feature.resume]: version } : {}),
      ...(capabilities.resumeAfterRestart ? { [Harness.Feature.resumeAfterRestart]: version } : {}),
      ...(capabilities.steer ? { [Harness.Feature.steer]: version } : {}),
    },
    interrupt: adapter.capabilities.interrupt,
    resume: capabilities.resume,
    steer: capabilities.steer,
  }
}
