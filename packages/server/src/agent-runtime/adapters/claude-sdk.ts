import type { Options, PermissionResult, Query, SDKUserMessage } from "@anthropic-ai/claude-agent-sdk"
import type { CallToolResult, Tool } from "@modelcontextprotocol/sdk/types.js"
import type { ChildProcess, ChildProcessWithoutNullStreams } from "node:child_process"
import spawn from "cross-spawn"
import type { Harness } from "@opencode/schema/harness"
import type { createHarnessTools, HarnessMcpServer } from "../../harness-tools"
import { nativeToolFailed } from "../../harness-tools"
import { harnessEnvironment, object, stopOwnedProcess, string, type Frame, type Wire } from "../../harness-wire"

type Tools = ReturnType<typeof createHarnessTools>
type Input = {
  executable: string
  directory: string
  environment?: Record<string, string>
  arguments: readonly string[]
  frame: (frame: Frame) => void
  exit: (detail: string) => void
  owned: (pid: number) => void
  tools: () => Tools | undefined
  run: Harness.Run
}

function sdkProcess(input: Pick<Input, "directory" | "environment" | "executable">, owned?: (child: ChildProcess) => void, args: readonly string[] = []): Options {
  const env = harnessEnvironment(input.environment)
  return {
    cwd: input.directory,
    env,
    pathToClaudeCodeExecutable:
      Bun.which(input.executable, { PATH: env.PATH ?? env.Path, cwd: input.directory }) ?? input.executable,
    spawnClaudeCodeProcess(options) {
      const child = spawn(options.command, [...options.args, ...args], {
        cwd: options.cwd,
        env: options.env,
        windowsHide: true,
        stdio: "pipe",
      })
      owned?.(child)
      if (!child.stdin || !child.stdout || !child.stderr)
        throw new Error("Claude Code protocol pipes are unavailable")
      return child as ChildProcessWithoutNullStreams
    },
  }
}

// Keep input idle while the SDK initializes. Catalog discovery never submits a turn.
export async function claudeSdkModels(input: Pick<Input, "directory" | "environment" | "executable">) {
  const sdk = await import("@anthropic-ai/claude-agent-sdk")
  const abort = new AbortController()
  async function* idle(): AsyncGenerator<SDKUserMessage> {
    if (!abort.signal.aborted)
      await new Promise<void>((resolve) => abort.signal.addEventListener("abort", () => resolve(), { once: true }))
  }
  const query = sdk.query({
    prompt: idle(),
    options: {
      ...sdkProcess(input),
      abortController: abort,
      settingSources: [],
      strictMcpConfig: true,
      settings: { disableAllHooks: true },
      persistSession: false,
    },
  })
  const timer = setTimeout(() => abort.abort(), 15_000)
  try {
    return (await query.supportedModels()).flatMap((m) =>
      m.value === "default" ? [] : [{ id: m.value, label: m.displayName || m.value, recommended: false }],
    )
  } finally {
    clearTimeout(timer)
    abort.abort()
    query.close()
  }
}

export function claudeSdkWire(input: Input): Wire {
  const abort = new AbortController()
  const approved = new Map<string, (result: PermissionResult) => void>()
  let child: ChildProcess | undefined
  let runtime: Query | undefined
  let opening: Promise<Frame> | undefined
  let closed = false
  let stream: ReadableStreamDefaultController<SDKUserMessage> | undefined
  const prompt = new ReadableStream<SDKUserMessage>({
    start(controller) {
      stream = controller
    },
    cancel() {
      stream = undefined
    },
  })
  async function* messages() {
    const reader = prompt.getReader()
    try {
      while (true) {
        const next = await reader.read()
        if (next.done) return
        yield next.value
      }
    } finally {
      reader.releaseLock()
    }
  }

  const stop = () => {
    if (closed) return
    closed = true
    abort.abort()
    stream?.close()
    stream = undefined
    runtime?.close()
    approved.clear()
  }
  const receive = async (query: Query) => {
    let detail = "Claude Agent SDK stream ended"
    try {
      for await (const message of query) if (!closed) input.frame(object(message))
    } catch {
      detail = "Claude Agent SDK stream failed. Check the configured Claude Code installation and account."
    } finally {
      if (!closed) {
        stop()
        input.exit(detail)
      }
    }
  }

  const canUseTool: NonNullable<Options["canUseTool"]> = (name, args, options) => {
    const id = crypto.randomUUID()
    return new Promise((resolve) => {
      const signal = AbortSignal.any([options.signal, abort.signal])
      const finish = (value: PermissionResult) => {
        approved.delete(id)
        signal.removeEventListener("abort", cancel)
        resolve(value)
      }
      const cancel = () => {
        finish({ behavior: "deny", message: "The permission request was cancelled." })
        if (!closed) input.frame({ type: "redcode.permission.cancelled", id })
      }
      if (signal.aborted) return cancel()
      signal.addEventListener("abort", cancel, { once: true })
      approved.set(id, finish)
      input.frame({
        type: "control_request",
        request_id: id,
        request: {
          subtype: "can_use_tool",
          tool_name: name,
          input: object(args),
          ...(options.suggestions ? { permission_suggestions: options.suggestions.map(object) } : {}),
        },
      })
    })
  }

  async function initialize(params: Frame): Promise<Frame> {
    const sdk = await import("@anthropic-ai/claude-agent-sdk")
    abort.signal.throwIfAborted()
    const tools = input.tools()
    const mcp = tools ? await mcpServers(sdk, tools) : undefined
    abort.signal.throwIfAborted()
    const start = input.run
    const append = string(params.appendSystemPrompt)
    const query = sdk.query({
      prompt: messages(),
      options: {
        abortController: abort,
        ...sdkProcess(input, (process) => {
          child = process
          if (process.pid) input.owned(process.pid)
        }, input.arguments),
        includePartialMessages: true,
        thinking: { type: "adaptive", display: "summarized" },
        settingSources: ["user", "project", "local"],
        permissionMode: start.permissionMode ?? "default",
        ...(start.permissionMode === "bypassPermissions" ? { allowDangerouslySkipPermissions: true } : {}),
        ...(start.model ? { model: start.model } : {}),
        ...(start.effort ? { effort: start.effort } : {}),
        ...(start.nativeID ? { resume: start.nativeID } : {}),
        ...(start.fork ? { forkSession: true } : {}),
        ...(mcp ? { mcpServers: mcp } : {}),
        systemPrompt: { type: "preset", preset: "claude_code", ...(append ? { append } : {}) },
        canUseTool,
      },
    })
    runtime = query
    void receive(query)
    const timeout = AbortSignal.any([abort.signal, AbortSignal.timeout(30_000)])
    const end = Promise.withResolvers<never>()
    const cancel = () => end.reject(new Error("Claude Agent SDK initialization did not finish"))
    timeout.addEventListener("abort", cancel, { once: true })
    if (timeout.aborted) cancel()
    try {
      return object(await Promise.race([query.initializationResult(), end.promise]))
    } finally {
      timeout.removeEventListener("abort", cancel)
    }
  }

  return {
    get pid() {
      return child?.pid
    },
    available: () => !closed && runtime !== undefined,
    async close() {
      stop()
      if (child) await stopOwnedProcess(child)
    },
    send(value) {
      if (closed) throw new Error("Claude Agent SDK session is closed")
      if (value.type === "user") {
        if (!stream) throw new Error("Claude Agent SDK input is closed")
        stream.enqueue(value as unknown as SDKUserMessage)
        return
      }
      const response = object(value.response)
      if (value.type === "control_response") {
        const answer = approved.get(string(response.request_id))
        if (answer) answer(object(response.response) as PermissionResult)
      }
    },
    async request(method, params) {
      if (method === "initialize") return (opening ??= initialize(params))
      if (method === "interrupt" && runtime) {
        await runtime.interrupt()
        return {}
      }
      throw new Error(`Claude Agent SDK does not implement ${method}`)
    },
  }
}

async function mcpServers(sdk: typeof import("@anthropic-ai/claude-agent-sdk"), tools: Tools) {
  const { CallToolRequestSchema, ListToolsRequestSchema, ToolSchema } = await import(
    "@modelcontextprotocol/sdk/types.js"
  )
  const names: HarnessMcpServer[] = ["redcode_wait", "redcode", "redcode_computer_use"]
  return Object.fromEntries(
    names.flatMap((name) => {
      const definitions: Tool[] = tools.list(name).map((tool) => ToolSchema.parse(tool))
      if (definitions.length === 0) return []
      const server = sdk.createSdkMcpServer({ name })
      server.instance.server.registerCapabilities({ tools: {} })
      server.instance.server.setRequestHandler(ListToolsRequestSchema, async () => ({ tools: definitions }))
      server.instance.server.setRequestHandler(
        CallToolRequestSchema,
        async (request, context): Promise<CallToolResult> => {
          try {
            const result = await tools.invoke(name, request.params.name, request.params.arguments, context.signal)
            return {
              content: [{ type: "text", text: JSON.stringify(result) ?? "" }],
              isError: nativeToolFailed(request.params.name, result),
            }
          } catch (error) {
            return {
              isError: true,
              content: [{ type: "text", text: error instanceof Error ? error.message : "Redcode tool failed" }],
            }
          }
        },
      )
      return [[name, server]]
    }),
  )
}
