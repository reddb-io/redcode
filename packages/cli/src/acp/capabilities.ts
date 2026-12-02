import type { ClientCapabilities } from "@agentclientprotocol/sdk/unstable"

export const ChildSessionUpdates = "opencode/child-session-updates"

export type ChildRouting = "parent" | "extension" | "standard"

export type Capabilities = ReturnType<typeof parse>

export function parse(client: ClientCapabilities | undefined) {
  const elicitation = client?.elicitation
  const compaction = client?.session?.compaction
  const childRouting: ChildRouting =
    client?.subagents != null ? "standard" : client?._meta?.[ChildSessionUpdates] === true ? "extension" : "parent"
  return {
    childRouting,
    formElicitation: elicitation?.form !== undefined && elicitation.form !== null,
    compaction: compaction !== undefined && compaction !== null,
  }
}

export * as ACPCapabilities from "./capabilities"
