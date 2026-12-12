import { Harness } from "@opencode/schema/harness"
import { object, string, type Frame, type Wire } from "../../harness-wire"
import { type AgentRuntimeAdapter } from "../adapter"
import { type AgentRuntimeEvent, type AgentRuntimeEventInput } from "../events"

type AcpSessionCapabilities = {
  loadSession: boolean
  resumeSession: boolean
}

const capabilitiesByRun = new Map<string, AcpSessionCapabilities>()
const loadingRuns = new Set<string>()
const knownTools = new Map<string, Set<string>>()

export type AcpInitializeInfo = {
  protocolVersion: number
  agentName?: string
  agentVersion?: string
  loadSession: boolean
  resumeSession: boolean
  authMethods: number
  authMethodIds: string[]
  antigravitySystemPromptAppend: boolean
}

async function initialize(
  wire: Wire,
  appVersion: string,
  driver: Harness.Driver = "acp",
): Promise<AcpInitializeInfo> {
  const result = await wire.request(
    "initialize",
    {
      protocolVersion: 1,
      clientCapabilities: {
        fs: { readTextFile: false, writeTextFile: false },
        terminal: false,
      },
      clientInfo: { name: "redcode", title: "Redcode", version: appVersion },
    },
    driver,
  )
  const agentCapabilities = object(result.agentCapabilities)
  const sessionCapabilities = object(agentCapabilities.sessionCapabilities)
  const agentInfo = object(result.agentInfo)
  const authMethods = Array.isArray(result.authMethods) ? result.authMethods.map(object) : []
  const antigravityMeta = object(object(agentCapabilities._meta).antigravity)
  return {
    protocolVersion: typeof result.protocolVersion === "number" ? result.protocolVersion : 1,
    agentName: string(agentInfo.title) || string(agentInfo.name) || undefined,
    agentVersion: string(agentInfo.version) || undefined,
    loadSession: agentCapabilities.loadSession === true,
    resumeSession: "resume" in sessionCapabilities && sessionCapabilities.resume !== null,
    authMethods: authMethods.length,
    authMethodIds: authMethods.map((item) => string(item.id)).filter(Boolean),
    antigravitySystemPromptAppend: object(antigravityMeta.systemPrompt).append === true,
  }
}

function count(value: unknown) {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null
}

function contentText(input: unknown): string {
  const block = object(input)
  if (block.type === "text") return string(block.text)
  if (block.type === "resource") return string(object(block.resource).text)
  if (block.type === "resource_link") return string(block.title) || string(block.name) || string(block.uri)
  return ""
}

function toolOutput(update: Frame): { output: string; diff: string } {
  const outputs: string[] = []
  const diffs: string[] = []
  if (Array.isArray(update.content)) {
    for (const raw of update.content) {
      const item = object(raw)
      if (item.type === "content") {
        const text = contentText(item.content)
        if (text) outputs.push(text)
        continue
      }
      if (item.type === "diff") {
        const filePath = string(item.path)
        const oldText = typeof item.oldText === "string" ? item.oldText : null
        const newText = string(item.newText)
        const lines = [
          filePath,
          ...(oldText === null
            ? newText.split("\n").map((line) => `+${line}`)
            : [
                ...oldText.split("\n").map((line) => `-${line}`),
                ...newText.split("\n").map((line) => `+${line}`),
              ]),
        ]
          .filter(Boolean)
          .join("\n")
        if (lines) diffs.push(lines)
      }
    }
  }
  if (!outputs.length && update.rawOutput !== undefined && update.rawOutput !== null) {
    outputs.push(typeof update.rawOutput === "string" ? update.rawOutput : JSON.stringify(update.rawOutput))
  }
  return {
    output: outputs.join("\n").slice(0, 8_000),
    diff: diffs.join("\n").slice(0, 16_000),
  }
}

function extractStringList(value: unknown): string[] {
  if (!Array.isArray(value)) return []
  return value.filter((item): item is string => typeof item === "string" && item.trim().length > 0)
}

function extractRawPaths(raw: Frame): string[] {
  const candidates = [
    string(raw.path),
    string(raw.filePath),
    string(raw.file_path),
    string(raw.targetFile),
    string(raw.target_file),
    string(raw.TargetFile),
    string(raw.AbsolutePath),
    string(raw.Path),
    string(raw.DirectoryPath),
    string(raw.SearchPath),
    ...extractStringList(raw.paths),
    ...extractStringList(raw.files),
  ].filter(Boolean)
  return [...new Set(candidates)]
}

function extractCommand(raw: Frame): string {
  const command = string(raw.command) || string(raw.cmd) || string(raw.CommandLine)
  if (command) {
    const args = extractStringList(raw.args ?? raw.argv)
    return args.length ? `${command} ${args.join(" ")}` : command
  }
  const argv = extractStringList(raw.argv)
  return argv.join(" ")
}

function extractSecurityWarnings(options: unknown): string[] {
  if (!Array.isArray(options)) return []
  const warnings: string[] = []
  for (const raw of options) {
    const meta = object(object(raw)._meta)
    const warning = string(meta["agy.security.warning"]) || string(meta.securityWarning)
    if (warning && !warnings.includes(warning)) warnings.push(warning)
  }
  return warnings
}

export function permissionDetail(params: Frame): string {
  const toolCall = object(params.toolCall)
  const locations = Array.isArray(toolCall.locations)
    ? toolCall.locations
        .map((loc) => {
          const item = object(loc)
          const locPath = string(item.path)
          const line = typeof item.line === "number" && Number.isFinite(item.line) ? `:${item.line}` : ""
          return locPath ? `${locPath}${line}` : ""
        })
        .filter(Boolean)
    : []
  const rawInput = object(toolCall.rawInput)
  const command = extractCommand(rawInput)
  const cwd = string(rawInput.cwd) || string(rawInput.Cwd) || string(rawInput.workingDirectory)
  const paths = locations.length ? locations : extractRawPaths(rawInput)
  const url = string(rawInput.url) || string(rawInput.Url)
  const warnings = extractSecurityWarnings(params.options)
  const lines = [
    command ? `$ ${command}` : "",
    cwd ? `cwd: ${cwd}` : "",
    paths.length ? paths.join(", ") : "",
    url,
    ...warnings.map((warning) => `Warning: ${warning}`),
  ].filter(Boolean)
  return lines.join("\n").slice(0, 4_000)
}

export function extractAvailableModels(
  result: Frame,
): Array<{ id: string; label: string; recommended: boolean }> | undefined {
  const models = object(result.models)
  const currentModelId = string(models.currentModelId)
  const rawList = Array.isArray(models.availableModels) ? models.availableModels : []
  const items = rawList
    .map((entry) => {
      const item = object(entry)
      const id = string(item.modelId) || string(item.id)
      if (!id) return null
      const label = string(item.name) || string(item.label) || id
      return { id, label, recommended: currentModelId ? id === currentModelId : false }
    })
    .filter((item): item is { id: string; label: string; recommended: boolean } => item !== null)
  if (!items.length) return undefined
  if (!items.some((item) => item.recommended)) items[0]!.recommended = true
  return items
}

function selectPermissionOption(options: unknown, allow: boolean, session: boolean | undefined): string | undefined {
  if (!Array.isArray(options)) return undefined
  const parsed = options.map(object).filter((opt) => string(opt.optionId))
  const byKind = (kind: string) => parsed.find((opt) => string(opt.kind) === kind)
  if (allow) {
    const preferred = session
      ? (byKind("allow_always") ?? byKind("allow_once"))
      : (byKind("allow_once") ?? byKind("allow_always"))
    const fallback = parsed.find((opt) => string(opt.kind).startsWith("allow"))
    return string((preferred ?? fallback)?.optionId) || undefined
  }
  const preferred = byKind("reject_once") ?? byKind("reject_always")
  const fallback = parsed.find((opt) => string(opt.kind).startsWith("reject"))
  return string((preferred ?? fallback)?.optionId) || undefined
}

function promptUsage(result: Frame) {
  const usage = object(result.usage)
  if (!Object.keys(usage).length) return null
  return {
    input: count(usage.inputTokens),
    output: count(usage.outputTokens),
    reasoning: count(usage.thoughtTokens),
    cache: { read: count(usage.cachedReadTokens), write: count(usage.cachedWriteTokens) },
  }
}

function events(input: AgentRuntimeEventInput): AgentRuntimeEvent[] {
  const frame = input.frame
  if (input.turn && String(frame.id ?? "") === input.turn && ("result" in frame || "error" in frame)) {
    knownTools.delete(input.run.id)
    if ("error" in frame && frame.error !== undefined) {
      const error = object(frame.error)
      const detail = string(error.message) || "ACP execution failed"
      return [
        {
          type: "completed",
          outcome: "failed",
          detail,
          metrics: [
            {
              identity: `turn:${input.turn}`,
              tokens: null,
              cost: null,
              scope: "interaction",
              status: "failed",
            },
          ],
        },
      ]
    }
    const result = object(frame.result)
    const stopReason = string(result.stopReason)
    const outcome =
      stopReason === "cancelled" ? "interrupted" : stopReason === "refusal" ? "failed" : "completed"
    const tokens = promptUsage(result)
    return [
      {
        type: "completed",
        outcome,
        detail: outcome === "failed" ? "ACP agent refused the request" : undefined,
        metrics: [
          {
            identity: `turn:${input.turn}`,
            tokens,
            cost: null,
            scope: "interaction",
            status: outcome === "failed" ? "failed" : outcome === "interrupted" ? "cancelled" : "succeeded",
          },
        ],
      },
    ]
  }

  const method = string(frame.method)
  const params = object(frame.params)

  if (frame.id !== undefined && method) {
    if (method === "session/request_permission") {
      const toolCall = object(params.toolCall)
      const options = Array.isArray(params.options) ? params.options.map(object) : []
      const hasAlways = options.some((opt) => string(opt.kind) === "allow_always")
      return [
        {
          type: "request",
          frame,
          key: String(frame.id),
          title: string(toolCall.title) || string(toolCall.name) || "Permission request",
          detail: permissionDetail(params),
          questions: [],
          session: hasAlways,
          supported: true,
        },
      ]
    }
    return [
      {
        type: "request",
        frame,
        key: String(frame.id),
        title: method,
        detail: "",
        questions: [],
        supported: false,
      },
    ]
  }

  if (method !== "session/update") return []
  const update = object(params.update)
  const kind = string(update.sessionUpdate)

  if (kind === "agent_message_chunk") {
    const text = contentText(update.content)
    return text ? [{ type: "text", text }] : []
  }

  if (kind === "agent_thought_chunk") {
    const text = contentText(update.content)
    return text ? [{ type: "reasoning", text }] : []
  }

  if (kind === "plan") {
    const entries = Array.isArray(update.entries) ? update.entries : []
    return [
      {
        type: "todos",
        todos: entries.map((raw, index) => {
          const entry = object(raw)
          const status = string(entry.status)
          return {
            id: String(index + 1),
            content: string(entry.content),
            status:
              status === "in_progress" ? "in_progress" : status === "completed" ? "completed" : "pending",
          }
        }),
      },
    ]
  }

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
      const { output, diff } = toolOutput(update)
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

  if (kind === "usage_update") {
    const costObj = object(update.cost)
    const cost = count(costObj.amount)
    if (cost === null) return []
    return [
      {
        type: "usage",
        metric: {
          identity: `acp-usage:${cost}:${count(update.used) ?? ""}`,
          tokens: null,
          cost,
          scope: "session",
          status: "busy",
          pricing: "reported",
        },
      },
    ]
  }

  return []
}

export const AcpAgentRuntime: AgentRuntimeAdapter = {
  driver: "acp",
  environment: {},
  reservedArguments: [],
  permissionModes: ["default", "plan"],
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
  accepts(input) {
    if (loadingRuns.has(input.run.id)) return false
    const frame = input.frame
    if (input.turn && String(frame.id ?? "") === input.turn && ("result" in frame || "error" in frame))
      return true
    const params = object(frame.params)
    const sessionId = string(params.sessionId)
    if (sessionId && input.run.nativeID && sessionId !== input.run.nativeID) return false
    return true
  },
  events,
  async initialize(input) {
    const info = await initialize(input.wire, input.appVersion)
    capabilitiesByRun.set(input.run.id, {
      loadSession: info.loadSession,
      resumeSession: info.resumeSession,
    })
  },
  async open(input) {
    const caps = capabilitiesByRun.get(input.run.id)
    if (input.run.nativeID) {
      if (caps?.resumeSession) {
        const result = await input.wire.request(
          "session/resume",
          { sessionId: input.run.nativeID, cwd: input.directory, mcpServers: [] },
          "acp",
        )
        const effectiveModel = string(object(result.models).currentModelId) || undefined
        return { nativeID: input.run.nativeID, effectiveModel }
      }
      if (caps?.loadSession) {
        loadingRuns.add(input.run.id)
        try {
          const result = await input.wire.request(
            "session/load",
            { sessionId: input.run.nativeID, cwd: input.directory, mcpServers: [] },
            "acp",
          )
          const effectiveModel = string(object(result.models).currentModelId) || undefined
          return { nativeID: input.run.nativeID, effectiveModel }
        } finally {
          loadingRuns.delete(input.run.id)
        }
      }
      throw new Error("This ACP agent does not support resuming or loading existing sessions")
    }

    const result = await input.wire.request(
      "session/new",
      { cwd: input.directory, mcpServers: [] },
      "acp",
    )
    const nativeID = string(result.sessionId)
    if (!nativeID) throw new Error("ACP agent did not return a sessionId")
    let effectiveModel = string(object(result.models).currentModelId) || undefined

    if (input.run.model && input.run.model !== effectiveModel) {
      const updated = await input.wire
        .request("session/set_model", { sessionId: nativeID, modelId: input.run.model }, "acp")
        .then(() => true)
        .catch(() => false)
      if (updated) effectiveModel = input.run.model
    }

    if (input.run.permissionMode === "plan") {
      const modes = object(result.modes)
      const available = Array.isArray(modes.availableModes) ? modes.availableModes.map(object) : []
      const planMode = available.find((mode) => string(mode.id).toLowerCase() === "plan")
      if (planMode) {
        await input.wire
          .request("session/set_mode", { sessionId: nativeID, modeId: string(planMode.id) }, "acp")
          .catch(() => undefined)
      }
    }

    return { nativeID, effectiveModel }
  },
  async prompt(input) {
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
    return { turn }
  },
  async interrupt(input) {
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
    const optionId = selectPermissionOption(params.options, input.answer.allow, input.answer.session)
    input.wire.send({
      jsonrpc: "2.0",
      id,
      result: {
        outcome: optionId ? { outcome: "selected", optionId } : { outcome: "cancelled" },
      },
    })
  },
  launchArgs: () => [],
  cleanup(runID) {
    capabilitiesByRun.delete(runID)
    loadingRuns.delete(runID)
    knownTools.delete(runID)
  },
}

export const AcpRuntimeProtocol = {
  initialize,
  permissionDetail,
  selectPermissionOption,
  toolOutput,
  promptUsage,
  contentText,
  extractAvailableModels,
}
