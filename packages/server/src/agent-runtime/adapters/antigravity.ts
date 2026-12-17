import { sessionServers } from "../acp-servers"
import { type Harness } from "@opencode/schema/harness"
import { object, string, type Frame, type Wire } from "../../harness-wire"
import { type AgentRuntimeAdapter } from "../adapter"
import { resumeSession } from "../acp-resume"
import {
  ANTIGRAVITY_OPEN_MODEL_ACCESS_VERSION,
  ANTIGRAVITY_PROMPT_STEERING_VERSION,
  antigravityVersionAtLeast,
} from "../antigravity-usage"
import { type AgentRuntimeEvent, type AgentRuntimeEventInput } from "../events"
import { AcpAgentRuntime, AcpRuntimeProtocol } from "./acp"

/**
 * Prefix printed to stdout by `agy acp` before JSON-RPC framing when browser OAuth is required.
 */
export const ANTIGRAVITY_AUTH_STDOUT_PREFIX = "Open the following link to authenticate the ACP server: "

type AntigravityRunCapabilities = {
  httpMcp: boolean
  loadSession: boolean
  resumeSession: boolean
  supportsSystemPromptAppend: boolean
  supportsPromptSteering: boolean
  agentVersion?: string
}

const capabilitiesByRun = new Map<string, AntigravityRunCapabilities>()
const loadingRuns = new Set<string>()
const knownTools = new Map<string, Set<string>>()
// Each steer is a separate ACP prompt, but all outstanding prompts belong to one Redcode turn.
const promptIDs = new Map<string, Set<string>>()

export function extractAntigravityAuthorizationUrl(line: string): string | undefined {
  const trimmed = line.trim()
  if (!trimmed.startsWith(ANTIGRAVITY_AUTH_STDOUT_PREFIX)) return undefined
  const candidate = trimmed.slice(ANTIGRAVITY_AUTH_STDOUT_PREFIX.length).trim()
  if (!candidate || candidate.length > 16_384) return undefined
  try {
    const url = new URL(candidate)
    if (url.origin !== "https://accounts.google.com" || url.username || url.password) return undefined
    return url.toString()
  } catch {
    return undefined
  }
}

export type AntigravityInitializeInfo = Awaited<ReturnType<typeof AcpRuntimeProtocol.initialize>> & {
  supportsPromptSteering: boolean
  openModelAccess: boolean
}

async function initialize(wire: Wire, appVersion: string): Promise<AntigravityInitializeInfo> {
  const info = await AcpRuntimeProtocol.initialize(wire, appVersion, "antigravity")
  return {
    ...info,
    supportsPromptSteering: antigravityVersionAtLeast(info.agentVersion, ANTIGRAVITY_PROMPT_STEERING_VERSION),
    openModelAccess:
      info.agentVersion === undefined ||
      antigravityVersionAtLeast(info.agentVersion, ANTIGRAVITY_OPEN_MODEL_ACCESS_VERSION),
  }
}

async function probeCatalog(
  wire: Wire,
  directory: string,
): Promise<{
  models?: Array<{ id: string; label: string; recommended: boolean }>
  currentModelId?: string
}> {
  const result = await wire.request("session/new", { cwd: directory, mcpServers: [] }, "antigravity")
  return {
    models: AcpRuntimeProtocol.extractAvailableModels(result),
    currentModelId: string(object(result.models).currentModelId) || undefined,
  }
}

function isInteractionRequest(toolCall: Frame): boolean {
  const id = string(toolCall.toolCallId)
  const kind = string(toolCall.kind)
  return id.startsWith("interaction_") || kind === "interaction" || kind === "question"
}

function parseInteractionQuestions(params: Frame): Harness.Question[] {
  const toolCall = object(params.toolCall)
  const rawInput = object(toolCall.rawInput)
  const options = Array.isArray(params.options) ? params.options.map(object) : []
  const ids = options.map((option) => string(option.optionId))
  if (!ids.length || ids.some((id) => !id.trim()) || new Set(ids).size !== ids.length) return []
  const labels = options.map(
    (option) => string(option.name).trim() || string(option.label).trim() || string(option.optionId),
  )
  // Keep the label even when the agent uses opaque numeric IDs for duplicate choices.
  const optionLabels = new Set(labels).size === labels.length
    ? labels
    : labels.map((label, index) => `${index + 1}. ${label}`)
  const questions = Array.isArray(rawInput.questions) ? rawInput.questions : []
  // An ACP permission response carries exactly one optionId.
  if (questions.length > 1) return []
  const question = object(questions[0])
  const promptText =
    string(question.question) ||
    string(question.text) ||
    string(question.prompt) ||
    string(rawInput.question) ||
    string(rawInput.prompt) ||
    string(toolCall.title) ||
    string(toolCall.name) ||
    "Antigravity requested input"

  return [
    {
      id: string(toolCall.toolCallId) || "interaction",
      text: promptText,
      options: optionLabels,
    },
  ]
}

function selectInteractionOption(params: Frame, answers: Harness.Answer["answers"]): string | undefined {
  const [question] = parseInteractionQuestions(params)
  if (!question || !Array.isArray(params.options)) return
  const answer = answers[question.id]?.trim()
  if (!answer) return
  const ids = params.options.map((option) => string(object(option).optionId))
  const index = question.options.indexOf(answer)
  if (index >= 0) return ids[index]
  // Older clients can still submit an opaque option ID.
  return ids.includes(answer) ? answer : undefined
}

function selectModeId(availableModes: unknown, permissionMode: Harness.PermissionMode | undefined): string | undefined {
  if (!permissionMode || permissionMode === "default" || !Array.isArray(availableModes)) return undefined
  const modes = availableModes.map(object)
  const desired =
    permissionMode === "plan"
      ? ["plan", "planning"]
      : permissionMode === "bypassPermissions"
        ? ["yolo", "bypass", "full_access", "full-access", "auto_approve"]
        : permissionMode === "auto"
          ? ["auto", "agent", "default"]
          : []
  for (const candidate of desired) {
    const found = modes.find(
      (mode) =>
        string(mode.id).toLowerCase() === candidate || string(mode.name).toLowerCase().includes(candidate),
    )
    if (found) return string(found.id) || undefined
  }
  return undefined
}

function events(input: AgentRuntimeEventInput): AgentRuntimeEvent[] {
  const frame = input.frame
  const method = string(frame.method)
  const params = object(frame.params)

  // Antigravity uses `session/request_permission` with `interaction_*` toolCallIds for native user questions.
  if (frame.id !== undefined && method === "session/request_permission") {
    const toolCall = object(params.toolCall)
    if (isInteractionRequest(toolCall)) {
      const questions = parseInteractionQuestions(params)
      return [
        {
          type: "request",
          frame,
          key: String(frame.id),
          title: string(toolCall.title) || "Antigravity Question",
          detail: AcpRuntimeProtocol.permissionDetail(params),
          questions,
          supported: questions.length === 1,
        },
      ]
    }
  }

  // Handle tool_call updates cleanly per Antigravity run ID, then delegate standard ACP framing.
  if (method === "session/update") {
    const update = object(params.update)
    const kind = string(update.sessionUpdate)
    if (kind === "tool_call" || kind === "tool_call_update") {
      const id = string(update.toolCallId)
      if (!id) return []
      const out: AgentRuntimeEvent[] = []
      let seen = knownTools.get(input.run.id)
      if (!seen) {
        seen = new Set()
        knownTools.set(input.run.id, seen)
      }
      if (!seen.has(id)) {
        seen.add(id)
        const name = string(update.name) || string(update.kind) || "tool"
        const title = string(update.title) || name
        out.push({ type: "tool", id, name, title })
      }
      const status = string(update.status)
      if (status === "completed" || status === "failed") {
        const { output, diff } = AcpRuntimeProtocol.toolOutput(update)
        out.push({
          type: "tool.result",
          id,
          status: status === "failed" ? "failed" : "succeeded",
          output,
          ...(diff ? { diff } : {}),
        })
      }
      return out
    }
  }

  if (input.turn && ("result" in frame || "error" in frame)) {
    const id = String(frame.id ?? "")
    const pending = promptIDs.get(input.run.id)
    if (pending && !pending.delete(id)) return []
    if (!pending && id !== input.turn) return []
    const events = AcpAgentRuntime.events({ ...input, turn: id })
    const end = events.find((event) => event.type === "completed")
    if (end && pending?.size && (end.outcome === "completed" || id !== input.turn)) {
      const updates: AgentRuntimeEvent[] = end.metrics.map((metric) => ({ type: "usage", metric }))
      if (end.detail) updates.push({ type: "error", text: end.detail })
      return updates
    }
    promptIDs.delete(input.run.id)
    knownTools.delete(input.run.id)
    return events
  }

  return AcpAgentRuntime.events(input)
}

export const AntigravityAgentRuntime: AgentRuntimeAdapter = {
  driver: "antigravity",
  environment: {
    AGY_CLI_DISABLE_AUTO_UPDATE: "1",
    PYTHONUNBUFFERED: "1",
  },
  reservedArguments: ["acp", "--login"],
  permissionModes: ["default", "plan", "auto", "bypassPermissions"],
  installPackage: "",
  capabilities: {
    backgroundWork: false,
    declineMessage: false,
    fork: false,
    interrupt: true,
    mcpApps: false,
    multipleThreadsPerRuntime: false,
    resume: true,
    resumeAfterRestart: true,
    steer: false,
  },
  sessionCapabilities(runID) {
    const caps = capabilitiesByRun.get(runID)
    const resume = !!(caps?.resumeSession || caps?.loadSession)
    return { resume, resumeAfterRestart: resume, steer: caps?.supportsPromptSteering ?? false }
  },
  accepts(input) {
    if (loadingRuns.has(input.run.id)) return false
    const frame = input.frame
    if (input.turn && String(frame.id ?? "") === input.turn && ("result" in frame || "error" in frame)) return true
    const params = object(frame.params)
    const sessionId = string(params.sessionId)
    if (sessionId && input.run.nativeID && sessionId !== input.run.nativeID) return false
    return true
  },
  events,
  async initialize(input) {
    const info = await initialize(input.wire, input.appVersion)
    capabilitiesByRun.set(input.run.id, {
      httpMcp: info.httpMcp,
      loadSession: info.loadSession,
      resumeSession: info.resumeSession,
      supportsSystemPromptAppend: info.antigravitySystemPromptAppend,
      supportsPromptSteering: info.supportsPromptSteering,
      agentVersion: info.agentVersion,
    })
  },
  async open(input) {
    const caps = capabilitiesByRun.get(input.run.id)
    const mcpServers = sessionServers(input.mcpServers, caps?.httpMcp)
    // Only Redcode's explicitly bound bridge needs direct tools. Leave project MCPs lazy.
    const eager = input.computerUse && antigravityVersionAtLeast(caps?.agentVersion, "1.5.26")
      && mcpServers.some((server) => server.name === "redcode_computer_use" && server.type === "http")
    const meta = eager ? { antigravity: { eagerMcpServers: ["redcode_computer_use"] } } : undefined
    if (input.run.nativeID) {
      return resumeSession({
        wire: input.wire, driver: "antigravity", runID: input.run.id, sessionId: input.run.nativeID,
        cwd: input.directory, mcpServers, capabilities: caps, loading: loadingRuns, meta,
      })
    }

    const result = await input.wire.request(
      "session/new",
      {
        cwd: input.directory,
        mcpServers,
        ...(caps?.supportsSystemPromptAppend
          ? {
              _meta: {
                antigravity: {
                  ...meta?.antigravity,
                  systemPrompt: {
                    append: "You are running inside a Redcode managed workspace session.",
                  },
                },
              },
            }
          : meta && { _meta: meta }),
      },
      "antigravity",
    )
    const nativeID = string(result.sessionId)
    if (!nativeID) throw new Error("Antigravity ACP server did not return a sessionId")
    let effectiveModel = string(object(result.models).currentModelId) || undefined

    if (input.run.model && input.run.model !== effectiveModel) {
      const updated = await input.wire
        .request("session/set_model", { sessionId: nativeID, modelId: input.run.model }, "antigravity")
        .then(() => true)
        .catch(() => false)
      if (updated) effectiveModel = input.run.model
    }

    const modeId = selectModeId(object(result.modes).availableModes, input.run.permissionMode)
    if (modeId) {
      await input.wire
        .request("session/set_mode", { sessionId: nativeID, modeId }, "antigravity")
        .catch(() => undefined)
    }

    return { nativeID, effectiveModel }
  },
  async prompt(input) {
    if (input.steer && !capabilitiesByRun.get(input.run.id)?.supportsPromptSteering)
      throw new Error("This Antigravity CLI cannot steer an active turn. Queue the instruction instead.")
    const pending = promptIDs.get(input.run.id)
    if (input.steer && (!input.turn || !pending?.size)) throw new Error("The Antigravity turn has already finished.")
    const turn = crypto.randomUUID()
    const blocks = [
      ...(input.prompt.images ?? []).map((image) => ({
        type: "image",
        mimeType: image.mediaType,
        data: image.data,
      })),
      ...(input.prompt.text.trim() ? [{ type: "text", text: input.prompt.text }] : []),
    ]
    input.wire.send({
      jsonrpc: "2.0",
      id: turn,
      method: "session/prompt",
      params: {
        sessionId: input.run.nativeID ?? "",
        prompt: blocks,
      },
    })
    if (input.steer && pending) {
      pending.add(turn)
      return {}
    }
    promptIDs.set(input.run.id, new Set([turn]))
    return { turn }
  },
  async interrupt(input) {
    promptIDs.delete(input.run.id)
    knownTools.delete(input.run.id)
    input.wire.send({
      jsonrpc: "2.0",
      method: "session/cancel",
      params: { sessionId: input.run.nativeID ?? "" },
    })
  },
  answer(input) {
    const id = input.item.frame.id ?? input.answer.request
    if (input.item.request.kind === "unsupported") {
      input.wire.send({ jsonrpc: "2.0", id, error: { code: -32601, message: "Unsupported by Redcode" } })
      return
    }
    const params = object(input.item.frame.params)
    if (input.item.request.kind === "question") {
      if (!input.answer.allow) {
        input.wire.send({ jsonrpc: "2.0", id, result: { outcome: { outcome: "cancelled" } } })
        return
      }
      const optionId = selectInteractionOption(params, input.answer.answers)
      if (!optionId) throw new Error("Choose one of the options offered by Antigravity.")
      input.wire.send({ jsonrpc: "2.0", id, result: { outcome: { outcome: "selected", optionId } } })
      return
    }
    const optionId = AcpRuntimeProtocol.selectPermissionOption(
      params.options,
      input.answer.allow,
      input.answer.session,
    )
    input.wire.send({
      jsonrpc: "2.0",
      id,
      result: {
        outcome: optionId ? { outcome: "selected", optionId } : { outcome: "cancelled" },
      },
    })
  },
  launchArgs: () => ["acp"],
  cleanup(runID) {
    capabilitiesByRun.delete(runID)
    loadingRuns.delete(runID)
    knownTools.delete(runID)
    promptIDs.delete(runID)
  },
}

export const AntigravityRuntimeProtocol = {
  initialize,
  probeCatalog,
  extractAuthorizationUrl: extractAntigravityAuthorizationUrl,
  AUTH_STDOUT_PREFIX: ANTIGRAVITY_AUTH_STDOUT_PREFIX,
}
