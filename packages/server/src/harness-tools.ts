import type { Harness } from "@opencode/schema/harness"
import { browserWorkflow } from "@opencode/plugin-browser/guidance"
import { z } from "zod"
import type { createHarnessTasks } from "./harness-tasks"
import type { Frame } from "./harness-wire"

export type ComputerUseTool = {
  name: string
  description?: string
  inputSchema: Frame
  annotations?: { readOnlyHint?: boolean; destructiveHint?: boolean; openWorldHint?: boolean; idempotentHint?: boolean }
}

export type ComputerUseBridge = {
  tools: ReadonlyArray<ComputerUseTool>
  call: (name: string, args: unknown, signal: AbortSignal) => Promise<unknown>
  close: () => Promise<void>
}
export type HarnessMcpServer = "redcode_wait" | "redcode" | "redcode_computer_use"

export function nativeToolFailed(name: string, result: unknown) {
  if (typeof result === "object" && result !== null && "isError" in result && result.isError === true) return true
  return name === "redcode_background_wait" &&
    !(typeof result === "object" && result !== null && "state" in result && result.state === "settled")
}

const WaitInput = z
  .object({ taskID: z.string().min(1), timeoutMs: z.number().int().min(1000).max(30000).optional() })
  .strict()
const CodexCall = z.object({
  id: z.union([z.string(), z.number()]),
  method: z.literal("item/tool/call"),
  params: z.object({
    threadId: z.string(),
    turnId: z.string(),
    callId: z.string(),
    tool: z.string(),
    namespace: z.null().optional(),
    arguments: z.json(),
  }),
})
const ClaudeCall = z.object({
  type: z.literal("control_request"),
  request_id: z.string(),
  request: z.object({
    subtype: z.literal("mcp_message"),
    server_name: z.enum(["redcode_wait", "redcode", "redcode_computer_use"]),
    message: z.object({
      jsonrpc: z.literal("2.0"),
      id: z.union([z.string(), z.number()]).optional(),
      method: z.string(),
      params: z.record(z.string(), z.json()).optional(),
    }),
  }),
})

export const backgroundWaitTool = {
  name: "redcode_background_wait",
  description:
    "Wait for a recorded Monitor or command task from this harness run. Use its native task ID. Waits at most 30 seconds, without starting, stopping or resuming work. A settled wait is not proof of success: inspect task.status and task.output. On timeout, decide whether to wait again. Do not wait for services or watchers you intend to leave running.",
  inputSchema: {
    type: "object",
    additionalProperties: false,
    required: ["taskID"],
    properties: {
      taskID: { type: "string", minLength: 1 },
      timeoutMs: { type: "integer", minimum: 1000, maximum: 30000, default: 10000 },
    },
  },
}

export const delegationTools: Array<{ name: string; description: string; inputSchema: Frame }> = [
  {
    name: "redcode_delegate_task",
    description:
      "Delegate a task to Redcode or a configured Codex or Claude harness in this checkout. This creates a child task, not a user-requested conversation. Reuse a requestID to replay an admission. Give a replacement after cancellation a new requestID. The result is delivered back when the parent is ready.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["requestID", "driver", "task"],
      properties: {
        requestID: { type: "string", minLength: 1, maxLength: 200 },
        driver: { type: "string", enum: ["redcode", "codex", "claude", "acp", "antigravity"] },
        task: { type: "string", minLength: 1 },
      },
    },
  },
  {
    name: "redcode_task_status",
    description:
      "Inspect a task delegated by this harness, including its state, output and pending requests. A waiting task may need the user's attention.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["taskID"],
      properties: { taskID: { type: "string", minLength: 1 } },
    },
  },
  {
    name: "redcode_task_cancel",
    description: "Interrupt a running task delegated by this harness. Completed results remain available.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["taskID"],
      properties: { taskID: { type: "string", minLength: 1 } },
    },
  },
]

const TaskInput = z.object({ taskID: z.string().min(1) }).strict()

/** Per-process protocol bridge. Callers can name tasks, never another harness or filesystem path. */
export function createHarnessTools(input: {
  driver: Harness.Driver
  wait: (
    taskID: string,
    timeoutMs: number,
    signal: AbortSignal,
  ) => ReturnType<ReturnType<typeof createHarnessTasks>["wait"]>
  waitEnabled: boolean
  delegation?: {
    delegate: (args: unknown) => Promise<unknown>
    status: (id: string) => unknown
    cancel: (id: string) => Promise<unknown>
  }
  computerUse?: ComputerUseBridge
  send: (frame: Frame) => void
}) {
  const pending = new Map<string, { controller: AbortController; kind: "wait" | "computer-use" }>()
  const call = async (id: string, name: string, args: unknown) => {
    const computerUseName = decodeComputerUseToolName(name)
    if (computerUseName !== undefined) {
      if (!input.computerUse) throw new Error("Computer Use is not bound to this harness")
      if (pending.has(id)) throw new Error("This Computer Use request is already running")
      const controller = new AbortController()
      pending.set(id, { controller, kind: "computer-use" })
      try {
        return await input.computerUse.call(computerUseName, args, controller.signal)
      } finally {
        pending.delete(id)
      }
    }
    if (name !== "redcode_background_wait") {
      if (!input.delegation) throw new Error("Delegation is not enabled for this harness")
      if (name === "redcode_delegate_task") return input.delegation.delegate(args)
      const task = TaskInput.parse(args)
      if (name === "redcode_task_status") return input.delegation.status(task.taskID)
      if (name === "redcode_task_cancel") return input.delegation.cancel(task.taskID)
      throw new Error("Unsupported Redcode tool")
    }
    if (!input.waitEnabled) throw new Error("Background wait is not enabled for this harness")
    const parsed = WaitInput.safeParse(args)
    if (!parsed.success) throw new Error("Expected taskID and an optional timeoutMs from 1000 to 30000")
    if (pending.has(id)) throw new Error("This tool request is already waiting")
    const controller = new AbortController()
    pending.set(id, { controller, kind: "wait" })
    try {
      return await input.wait(parsed.data.taskID, parsed.data.timeoutMs ?? 10000, controller.signal)
    } finally {
      pending.delete(id)
    }
  }
  const list = (server: HarnessMcpServer): readonly ComputerUseTool[] => {
    if (server === "redcode_wait")
      return input.waitEnabled
        ? [{ ...backgroundWaitTool, annotations: { readOnlyHint: true, destructiveHint: false, openWorldHint: false } }]
        : []
    if (server === "redcode_computer_use") return input.computerUse?.tools ?? []
    return input.delegation ? delegationTools : []
  }
  const invoke = (server: HarnessMcpServer, id: string, name: string, args: unknown) => {
    if (!list(server).some((tool) => tool.name === name)) throw new Error("Unsupported Redcode observer method or tool")
    return call(id, server === "redcode_computer_use" ? encodeComputerUseToolName(name) : name, args)
  }
  return {
    list,
    async invoke(server: HarnessMcpServer, name: string, args: unknown, signal: AbortSignal) {
      signal.throwIfAborted()
      const id = crypto.randomUUID()
      const cancel = () => pending.get(id)?.controller.abort()
      signal.addEventListener("abort", cancel, { once: true })
      try {
        return await invoke(server, id, name, args)
      } finally {
        signal.removeEventListener("abort", cancel)
      }
    },
    cancel(id?: string) {
      if (id !== undefined) return pending.get(id)?.controller.abort()
      pending.forEach(({ controller }) => controller.abort())
    },
    cancelComputerUse() {
      pending.forEach(({ controller, kind }) => {
        if (kind === "computer-use") controller.abort()
      })
    },
    handle(frame: Frame) {
      if (input.driver === "codex") {
        const parsed = CodexCall.safeParse(frame)
        if (!parsed.success) return false
        void call(String(parsed.data.id), parsed.data.params.tool, parsed.data.params.arguments).then(
          (result) =>
            input.send({
              id: parsed.data.id,
              result: {
                contentItems: [{ type: "inputText", text: JSON.stringify(result) }],
                success: !nativeToolFailed(parsed.data.params.tool, result),
              },
            }),
          (error) =>
            input.send({
              id: parsed.data.id,
              result: {
                contentItems: [
                  { type: "inputText", text: error instanceof Error ? error.message : "Native wait failed" },
                ],
                success: false,
              },
            }),
        )
        return true
      }
      const parsed = ClaudeCall.safeParse(frame)
      if (!parsed.success) return false
      const message = parsed.data.request.message
      const server = parsed.data.request.server_name
      const reply = (response: Frame) =>
        input.send({
          type: "control_response",
          response: { subtype: "success", request_id: parsed.data.request_id, response: { mcp_response: response } },
        })
      if (message.id === undefined) {
        reply({ jsonrpc: "2.0", result: {} })
        return true
      }
      const id = message.id
      if (message.method === "initialize") {
        reply({
          jsonrpc: "2.0",
          id,
          result: {
            protocolVersion: message.params?.protocolVersion ?? "2024-11-05",
            capabilities: { tools: {} },
            serverInfo: { name: server, version: "1.0.0" },
          },
        })
        return true
      }
      if (message.method === "tools/list") {
        reply({
          jsonrpc: "2.0",
          id,
          result: {
            tools: [...list(server)],
          },
        })
        return true
      }
      if (message.method === "ping") {
        reply({ jsonrpc: "2.0", id, result: {} })
        return true
      }
      const name = message.params?.name
      if (message.method !== "tools/call" || typeof name !== "string" || !list(server).some((tool) => tool.name === name)) {
        reply({ jsonrpc: "2.0", id, error: { code: -32601, message: "Unsupported Redcode observer method or tool" } })
        return true
      }
      void invoke(server, parsed.data.request_id, name, message.params?.arguments).then(
        (result) =>
          reply({
            jsonrpc: "2.0",
            id,
            result: {
              content: [{ type: "text", text: JSON.stringify(result) }],
              isError: nativeToolFailed(name, result),
            },
          }),
        (error) =>
          reply({
            jsonrpc: "2.0",
            id,
            result: {
              content: [{ type: "text", text: error instanceof Error ? error.message : "Native wait failed" }],
              isError: true,
            },
          }),
      )
      return true
    },
  }
}

const COMPUTER_USE_PREFIX = "redcode_computer_use__"

export function encodeComputerUseToolName(name: string) {
  return `${COMPUTER_USE_PREFIX}${Buffer.from(name, "utf8").toString("base64url")}`
}

export function decodeComputerUseToolName(name: string) {
  if (!name.startsWith(COMPUTER_USE_PREFIX)) return undefined
  try {
    return Buffer.from(name.slice(COMPUTER_USE_PREFIX.length), "base64url").toString("utf8")
  } catch {
    return undefined
  }
}

export function computerUseDynamicTools(bridge?: ComputerUseBridge) {
  return (bridge?.tools ?? []).map((tool, index) => ({
    type: "function" as const,
    name: encodeComputerUseToolName(tool.name),
    description: [
      `${tool.name}: ${tool.description ?? "Operate the explicitly bound host."}`,
      ...(index === 0 ? [browserWorkflow] : []),
    ].join("\n"),
    inputSchema: tool.inputSchema,
  }))
}

export async function computerUseMcpMessage(bridge: ComputerUseBridge, input: unknown, signal?: AbortSignal) {
  const message = z
    .object({
      jsonrpc: z.literal("2.0"),
      id: z.union([z.string(), z.number()]).optional(),
      method: z.string(),
      params: z.record(z.string(), z.json()).optional(),
    })
    .parse(input)
  if (message.id === undefined) return null
  if (message.method === "initialize")
    return {
      jsonrpc: "2.0",
      id: message.id,
      result: {
        protocolVersion: message.params?.protocolVersion ?? "2024-11-05",
        capabilities: { tools: {} },
        serverInfo: { name: "redcode-computer-use", version: "1.0.0" },
      },
    }
  if (message.method === "ping") return { jsonrpc: "2.0", id: message.id, result: {} }
  if (message.method === "tools/list")
    return { jsonrpc: "2.0", id: message.id, result: { tools: bridge.tools } }
  const name = message.params?.name
  if (
    message.method !== "tools/call" ||
    typeof name !== "string" ||
    !bridge.tools.some((tool) => tool.name === name)
  )
    return { jsonrpc: "2.0", id: message.id, error: { code: -32601, message: "Unsupported Computer Use method or tool" } }
  try {
    const result = await bridge.call(name, message.params?.arguments, signal ?? new AbortController().signal)
    return { jsonrpc: "2.0", id: message.id, result }
  } catch (error) {
    return {
      jsonrpc: "2.0",
      id: message.id,
      result: {
        content: [{ type: "text", text: error instanceof Error ? error.message : "Computer Use failed" }],
        isError: true,
      },
    }
  }
}
