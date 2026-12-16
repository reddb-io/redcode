import { object, string, type Frame, type Wire } from "../harness-wire"

type ResumeInput = {
  wire: Pick<Wire, "request">
  driver: "antigravity" | "acp"
  runID: string
  sessionId: string
  cwd: string
  mcpServers: Frame[]
  meta?: Frame
  capabilities?: { resumeSession: boolean; loadSession: boolean }
  loading: Set<string>
}

/** Fall back only on JSON-RPC method-not-found. A failed connection may have already resumed the session. */
export async function resumeSession(input: ResumeInput) {
  const params = {
    sessionId: input.sessionId,
    cwd: input.cwd,
    mcpServers: input.mcpServers,
    ...(input.meta && { _meta: input.meta }),
  }
  const identity = (result: Frame) => ({
    nativeID: input.sessionId,
    effectiveModel: string(object(result.models).currentModelId) || undefined,
  })
  if (input.capabilities?.resumeSession) {
    try {
      return identity(await input.wire.request("session/resume", params, input.driver))
    } catch (error) {
      if (!input.capabilities.loadSession || !(error instanceof Error) || !("code" in error) || error.code !== -32601)
        throw error
    }
  }
  if (!input.capabilities?.loadSession) {
    const agent = input.driver === "antigravity" ? "Antigravity CLI version" : "ACP agent"
    throw new Error(`This ${agent} does not support resuming or loading existing sessions`)
  }
  input.loading.add(input.runID)
  try {
    return identity(await input.wire.request("session/load", params, input.driver))
  } finally {
    input.loading.delete(input.runID)
  }
}
