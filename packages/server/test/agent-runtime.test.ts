import { describe, expect, test } from "bun:test"
import { Harness } from "@opencode/schema/harness"
import { AbsolutePath } from "@opencode/schema/schema"
import path from "node:path"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { agentRuntime, agentRuntimes } from "../src/agent-runtime/registry"
import { harnessCapabilities } from "../src/agent-runtime/adapter"
import { createAgentRuntimeSupervisor } from "../src/agent-runtime/supervisor"
import { bindComputerUse } from "../src/agent-runtime/acp-computer-use"
import type { Wire } from "../src/harness-wire"

function run(driver: Harness.Driver): Harness.Run {
  return {
    id: "run",
    driver,
    directory: AbsolutePath.make("/workspace"),
    state: "starting",
    createdAt: "2026-11-08T00:00:00.000Z",
    queued: 0,
    capabilities: { interrupt: true, resume: true, steer: driver === "codex" },
    model: driver === "claude" ? "claude-opus" : "gpt-codex",
    nativeID: "native-session",
  }
}

describe("agent runtime registry", () => {
  test("registers each provider once and exposes honest harness capabilities", () => {
    expect(
      agentRuntimes()
        .map((adapter) => adapter.driver)
        .sort(),
    ).toEqual(["acp", "antigravity", "claude", "codex"])
    expect(agentRuntime("antigravity").capabilities).toMatchObject({
      interrupt: true,
      multipleThreadsPerRuntime: false,
      resume: true,
      resumeAfterRestart: true,
      steer: false,
    })
    expect(agentRuntime("acp").capabilities).toMatchObject({
      interrupt: true,
      multipleThreadsPerRuntime: false,
      resume: true,
      resumeAfterRestart: true,
      steer: false,
    })
    expect(agentRuntime("codex").capabilities).toMatchObject({
      interrupt: true,
      multipleThreadsPerRuntime: true,
      resumeAfterRestart: true,
      steer: true,
    })
    expect(agentRuntime("claude").capabilities).toMatchObject({
      interrupt: true,
      multipleThreadsPerRuntime: false,
      resumeAfterRestart: true,
      steer: true,
    })
    expect(harnessCapabilities(agentRuntime("codex"))).toMatchObject({
      protocol: 1,
      features: {
        "mcp.apps": 1,
        "runtime.multiple-threads": 1,
        "runtime.resume-after-restart": 1,
        "thread.resume": 1,
        "turn.interrupt": 1,
        "turn.steer": 1,
      },
      interrupt: true,
      resume: true,
      steer: true,
    })
  })

  test("keeps provider process arguments behind the adapter boundary", () => {
    const args = agentRuntime("claude").launchArgs(run("claude"))
    expect(args).toContain("--resume")
    expect(args).toContain("native-session")
    expect(args).toContain("--model")
    expect(args).toContain("claude-opus")
    expect(args).toContain("stream-json")
    expect(args).toContain("--include-partial-messages")
    expect(args.slice(args.indexOf("--thinking-display"), args.indexOf("--thinking-display") + 2)).toEqual([
      "--thinking-display",
      "summarized",
    ])
    for (const flag of ["--system-prompt", "--system-prompt-file", "--bare"]) expect(args).not.toContain(flag)
    expect(args.slice(args.indexOf("--permission-mode"), args.indexOf("--permission-mode") + 2)).toEqual([
      "--permission-mode",
      "default",
    ])
    expect(args).not.toContain("--allow-dangerously-skip-permissions")
    const configured = agentRuntime("claude").launchArgs({
      ...run("claude"),
      effort: "xhigh",
      permissionMode: "bypassPermissions",
    })
    expect(configured.slice(configured.indexOf("--effort"), configured.indexOf("--effort") + 2)).toEqual([
      "--effort",
      "xhigh",
    ])
    expect(configured).toContain("bypassPermissions")
    expect(configured).toContain("--allow-dangerously-skip-permissions")
    expect(agentRuntime("codex").launchArgs(run("codex"))).toEqual(["app-server"])
  })

  test("local Codex refuses to resume a different native thread", async () => {
    const runtime = run("codex")
    const wire = { request: async () => ({ thread: { id: "other-thread" } }) } as unknown as Wire
    await expect(
      agentRuntime("codex").open({ appVersion: "test", directory: runtime.directory, run: runtime, wire }),
    ).rejects.toThrow("different thread identity")
  })

  test("managed Codex refuses a different thread, model or provider on resume", async () => {
    const runtime = { ...run("codex"), providerInstanceID: `codex-chatgpt-${"a".repeat(64)}` }
    const original = { thread: { id: runtime.nativeID }, model: runtime.model, modelProvider: "openai_token_sharing" }
    for (const [result, message] of [
      [{ ...original, thread: { id: "other-thread" } }, "different thread identity"],
      [{ ...original, model: "other-model" }, "did not load the selected model"],
      [{ ...original, modelProvider: "openai" }, "did not select the Redcode ChatGPT connection"],
    ] as const) {
      const wire = { request: async () => result } as unknown as Wire
      await expect(
        agentRuntime("codex").open({ appVersion: "test", directory: runtime.directory, run: runtime, wire }),
      ).rejects.toThrow(message)
    }
  })
})

test("ACP desktop access is isolated by run, rejects browser origins and cancels work on revoke", async () => {
  const calls: AbortSignal[] = []
  const create = () =>
    bindComputerUse({
      tools: [{ name: "observe", description: "Read the test host", inputSchema: { type: "object" } }],
      async call(_name, _args, signal) {
        calls.push(signal)
        return { content: [] }
      },
      async close() {},
    })
  const first = create()
  const second = create()
  try {
    const a = first.expose()
    const b = second.expose()
    const send = (authorization: string, origin?: string) =>
      fetch(a.url, {
        method: "POST",
        headers: { authorization, "Content-Type": "application/json", ...(origin ? { origin } : {}) },
        body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "observe" } }),
      })
    expect((await send(b.headers[0]!.value)).status).toBe(403)
    expect((await send(a.headers[0]!.value, "https://example.org")).status).toBe(403)
    expect(calls).toHaveLength(0)
    expect(await (await send(a.headers[0]!.value)).json()).toMatchObject({ result: { content: [] } })
    expect(calls).toHaveLength(1)
    await first.close()
    expect(calls[0]!.aborted).toBeTrue()
      expect(first.tools).toHaveLength(0)
      await expect(first.call("observe", {}, new AbortController().signal)).rejects.toThrow("revoked")
      expect(calls).toHaveLength(1)
    expect(() => first.expose()).toThrow("unavailable")
  } finally {
    await Promise.all([first.close(), second.close()])
  }
})

describe("agent runtime event normalization", () => {
  test("Codex reconciles streamed prefixes, item snapshots and completed turns once", () => {
    const runtime = run("codex")
    const replies = new Map<string, string | null>()
    const emit = (method: string, params: Record<string, unknown>) =>
      agentRuntime("codex").events({
        run: runtime,
        replies,
        turn: "turn-1",
        frame: { method, params: { threadId: runtime.nativeID, ...params } },
      })
    const item = { type: "agentMessage", id: "reply", text: "Hello, world!" }
    const delta = { itemId: item.id, delta: "Hello" }
    expect(emit("item/agentMessage/delta", delta)).toEqual([{ type: "text", text: "Hello" }])
    expect(emit("item/completed", { item, threadId: "another" })).toEqual([])
    expect(emit("item/completed", { item })).toEqual([{ type: "text", text: ", world!" }])
    expect(emit("item/agentMessage/delta", delta)).toEqual([])
    const items = [
      item,
      { type: "plan", id: "plan", text: "Next steps" },
      { ...item, id: "final", text: "Finished" },
      { ...item, id: "draft", status: "interrupted", text: "" },
    ]
    expect(emit("turn/completed", { turn: { id: "older", items } })).toEqual([])
    expect(emit("turn/completed", { turn: { id: "turn-1", items } })).toMatchObject([
      { type: "text", text: "Next steps" },
      { type: "text", text: "Finished" },
      { type: "completed", outcome: "completed" },
    ])
  })

  test("Codex treats a retryable 429 as activity only for the affected thread", () => {
    const runtime = run("codex")
    const frame = (threadId?: string) => ({
      method: "error",
      params: { threadId, error: { message: "HTTP 429" }, willRetry: true },
    })
    const emit = (id?: string) => agentRuntime("codex").events({ frame: frame(id), run: runtime, turn: "turn-1" })
    expect(emit()).toEqual([])
    expect(emit("other")).toEqual([])
    expect(emit(runtime.nativeID)).toEqual([{ type: "activity", text: "Retrying: HTTP 429" }])
  })

  test("projects native context compaction without changing runtime identity", () => {
    const params = {
      threadId: "native-session",
      turnId: "turn-1",
      item: { type: "contextCompaction", id: "compact-1" },
    }
    const codex = (method: string) =>
      agentRuntime("codex").events({ run: run("codex"), turn: "turn-1", frame: { method, params } })
    expect(codex("item/started")).toEqual([
      { type: "tool", id: "compact-1", name: "compact", title: "Compacting context" },
    ])
    expect(codex("item/completed")).toEqual([
      { type: "tool.result", id: "compact-1", status: "succeeded", output: "Context compacted" },
    ])
    expect(
      agentRuntime("claude").events({
        run: run("claude"),
        turn: "",
        frame: { type: "system", subtype: "status", status: "compacting" },
      }),
    ).toEqual([{ type: "activity", text: "Compacting context" }])
    expect(
      agentRuntime("claude").events({
        run: run("claude"),
        turn: "",
        frame: { type: "system", subtype: "compact_boundary" },
      }),
    ).toEqual([{ type: "activity", text: "Context compacted" }])
  })

  test("scopes Codex frames and normalizes requests, usage and completion", () => {
    const adapter = agentRuntime("codex")
    const runtime = run("codex")
    expect(
      adapter.accepts({
        run: runtime,
        turn: "turn-1",
        frame: { method: "item/agentMessage/delta", params: { threadId: "foreign", delta: "ignore" } },
      }),
    ).toBeFalse()
    expect(
      adapter.events({
        run: runtime,
        turn: "turn-1",
        frame: {
          id: 7,
          method: "item/tool/requestUserInput",
          params: {
            threadId: "native-session",
            turnId: "turn-1",
            questions: [{ id: "choice", question: "Choose", options: [{ label: "Small" }] }],
          },
        },
      }),
    ).toMatchObject([
      {
        type: "request",
        key: "7",
        supported: true,
        questions: [{ id: "choice", text: "Choose", options: ["Small"] }],
      },
    ])
    expect(
      adapter.events({
        run: runtime,
        turn: "turn-1",
        frame: {
          method: "thread/tokenUsage/updated",
          params: {
            threadId: "native-session",
            tokenUsage: {
              total: { inputTokens: 100, cachedInputTokens: 80, outputTokens: 30, reasoningOutputTokens: 5 },
            },
          },
        },
      }),
    ).toMatchObject([
      { type: "usage", metric: { tokens: { input: 20, output: 25, reasoning: 5, cache: { read: 80 } } } },
    ])
    expect(
      adapter.events({
        run: runtime,
        turn: "turn-1",
        frame: {
          method: "turn/completed",
          params: { threadId: "native-session", turn: { id: "turn-1", status: "completed" } },
        },
      }),
    ).toMatchObject([{ type: "completed", outcome: "completed", metrics: [{ status: "succeeded" }] }])
  })

  test("normalizes Claude text, permissions and cumulative usage", () => {
    const adapter = agentRuntime("claude")
    const runtime = run("claude")
    expect(
      adapter.events({
        run: runtime,
        turn: "",
        frame: {
          type: "assistant",
          message: {
            content: [
              { type: "text", text: "done" },
              { type: "tool_use", name: "Bash" },
            ],
          },
          parent_tool_use_id: null,
        },
      }),
    ).toEqual([
      { type: "text", text: "done" },
      { type: "activity", text: "Bash" },
    ])
    const streamed = [
      { type: "stream_event", event: { type: "message_start", message: { id: "msg-1" } }, parent_tool_use_id: null },
      {
        type: "stream_event",
        event: { type: "content_block_delta", delta: { type: "text_delta", text: "str" } },
        parent_tool_use_id: null,
      },
      {
        type: "stream_event",
        event: { type: "content_block_delta", delta: { type: "text_delta", text: "eamed" } },
        parent_tool_use_id: null,
      },
      {
        type: "stream_event",
        event: { type: "content_block_delta", delta: { type: "text_delta", text: "subagent" } },
        parent_tool_use_id: "toolu-1",
      },
      {
        type: "assistant",
        message: {
          id: "msg-1",
          content: [
            { type: "thinking", thinking: "Check the file first." },
            { type: "thinking", thinking: "" },
            { type: "text", text: "streamed" },
            { type: "tool_use", name: "Read", input: { file_path: "/repo/README.md" } },
            { type: "tool_use", name: "Grep", input: { pattern: "TODO", path: "/repo/src" } },
            { type: "tool_use", name: "Bash", input: { command: "bun test\n--watch", description: "Run tests" } },
          ],
        },
        parent_tool_use_id: null,
      },
    ].flatMap((frame) => adapter.events({ run: runtime, turn: "", frame }))
    expect(streamed).toEqual([
      { type: "text", text: "str" },
      { type: "text", text: "eamed" },
      { type: "reasoning", text: "Check the file first." },
      { type: "activity", text: "Read · /repo/README.md" },
      { type: "activity", text: "Grep · TODO" },
      { type: "activity", text: "Bash · bun test" },
    ])
    expect(
      [
        {
          type: "assistant",
          message: {
            content: [
              { type: "text", text: "inner" },
              { type: "tool_use", name: "Grep", input: { pattern: "fixme" } },
            ],
          },
          parent_tool_use_id: "toolu-1",
        },
        { type: "rate_limit_event", rate_limit_info: { status: "allowed", rateLimitType: "five_hour" } },
        {
          type: "rate_limit_event",
          rate_limit_info: { status: "allowed_warning", rateLimitType: "seven_day", resetsAt: 1_800_000_000 },
        },
        { type: "rate_limit_event", rate_limit_info: { status: "rejected", rateLimitType: "five_hour" } },
      ].flatMap((frame) => adapter.events({ run: runtime, turn: "", frame })),
    ).toEqual([
      { type: "activity", text: "Subagent · Grep · fixme" },
      {
        type: "activity",
        text: "Claude is close to the 7-day usage limit. It resets at 2027-01-15T08:00:00.000Z.",
      },
      { type: "error", text: "Claude reached the 5-hour usage limit." },
    ])
    expect(
      adapter.events({
        run: runtime,
        turn: "",
        frame: {
          type: "control_request",
          request_id: "approval-1",
          request: { subtype: "can_use_tool", tool_name: "Bash", input: { command: "bun test" } },
        },
      }),
    ).toMatchObject([{ type: "request", key: "approval-1", title: "Bash", detail: "Bash\nbun test", supported: true }])
    // A file edit to approve reads as the file and the lines it changes.
    expect(
      adapter.events({
        run: runtime,
        turn: "",
        frame: {
          type: "control_request",
          request_id: "approval-2",
          request: {
            subtype: "can_use_tool",
            tool_name: "Edit",
            input: { file_path: "/repo/a.txt", old_string: "a", new_string: "b\nc", replace_all: false },
          },
        },
      }),
    ).toMatchObject([{ type: "request", detail: "Edit\n/repo/a.txt\n-a\n+b\n+c" }])
    expect(
      [
        {
          type: "control_request",
          request_id: "plan-1",
          request: {
            subtype: "can_use_tool",
            tool_name: "ExitPlanMode",
            input: { plan: "# Plan\n\n1. Add the test", planFilePath: "/home/user/.claude/plans/plan.md" },
          },
        },
        {
          type: "control_request",
          request_id: "question-1",
          request: {
            subtype: "can_use_tool",
            tool_name: "AskUserQuestion",
            input: { questions: [{ question: "Which size?", header: "Size", options: [{ label: "Small" }] }] },
          },
        },
        { type: "system", subtype: "status", status: null, permissionMode: "default" },
        { type: "system", subtype: "status", status: null, permissionMode: "dontAsk" },
      ].flatMap((frame) => adapter.events({ run: runtime, turn: "", frame })),
    ).toMatchObject([
      { type: "request", key: "plan-1", title: "ExitPlanMode", detail: "# Plan\n\n1. Add the test" },
      {
        type: "request",
        key: "question-1",
        detail: "",
        questions: [{ id: "Which size?", text: "Which size?", options: ["Small"] }],
      },
      { type: "permissionMode", mode: "default" },
    ])
    expect(
      adapter.events({
        run: runtime,
        turn: "",
        inputID: "prompt-1",
        frame: {
          type: "result",
          uuid: "result-1",
          session_id: "native-session",
          is_error: false,
          usage: { input_tokens: 20, output_tokens: 30, cache_read_input_tokens: 80 },
          total_cost_usd: 0.002,
          modelUsage: { opus: { inputTokens: 20, outputTokens: 30, cacheReadInputTokens: 80 } },
        },
      }),
    ).toMatchObject([
      {
        type: "completed",
        outcome: "completed",
        nativeID: "native-session",
        metrics: [
          { identity: "result:result-1", model: "opus", status: "succeeded" },
          { cost: 0.002, model: "opus", pricing: "estimated", status: "idle" },
        ],
      },
    ])
    // Claude Code ends an interrupted turn with this error result.
    expect(
      adapter.events({
        run: runtime,
        turn: "",
        frame: {
          type: "result",
          subtype: "error_during_execution",
          is_error: true,
          result: "",
          stop_reason: null,
          terminal_reason: "aborted_streaming",
          session_id: "native-session",
        },
      }),
    ).toMatchObject([
      { type: "completed", outcome: "interrupted", detail: undefined, metrics: [{ status: "cancelled" }, {}] },
    ])
  })
})

describe("agent runtime supervisor", () => {
  test("fans out a reusable runtime and fences a later generation", async () => {
    await using tmp = await tmpdir("redcode-agent-runtime-")
    const supervisor = createAgentRuntimeSupervisor()
    const fixture = path.resolve(import.meta.dir, "fixture/harness-process.ts")
    const args = [fixture, "codex", path.join(tmp.path, "wire.jsonl"), "app-server"]
    const frames = { first: [] as string[], second: [] as string[] }
    const first = supervisor.acquire({
      key: "codex:default",
      owner: "first",
      reusable: true,
      executable: process.execPath,
      args,
      directory: tmp.path,
      subscriber: { frame: (value) => frames.first.push(String(value.method)), exit: () => {} },
    })
    const second = supervisor.acquire({
      key: "codex:default",
      owner: "second",
      reusable: true,
      executable: process.execPath,
      args,
      directory: tmp.path,
      subscriber: { frame: (value) => frames.second.push(String(value.method)), exit: () => {} },
    })
    expect(first.created).toBeTrue()
    expect(second.created).toBeFalse()
    expect(second.generation).toBe(first.generation)
    expect(second.wire.pid).toBe(first.wire.pid)
    const initialized = { count: 0 }
    await Promise.all([
      first.initialize(async () => {
        initialized.count++
        await first.wire.request("initialize", {}, "codex")
      }),
      second.initialize(async () => {
        initialized.count++
        await second.wire.request("initialize", {}, "codex")
      }),
    ])
    expect(initialized.count).toBe(1)
    const opened = await first.wire.request("thread/start", {}, "codex")
    await first.wire.request(
      "turn/start",
      { threadId: (opened.thread as { id: string }).id, input: [{ type: "text", text: "hello" }] },
      "codex",
    )
    await until(
      () => frames.first.includes("turn/completed") && frames.second.includes("turn/completed"),
      () => JSON.stringify(frames),
    )
    await first.release()
    expect(supervisor.snapshot()[0]?.owners).toEqual(["second"])
    await second.release()
    expect(supervisor.snapshot()).toEqual([])

    const third = supervisor.acquire({
      key: "codex:default",
      owner: "third",
      reusable: true,
      executable: process.execPath,
      args,
      directory: tmp.path,
      subscriber: { frame: () => {}, exit: () => {} },
    })
    expect(third.created).toBeTrue()
    expect(third.generation).not.toBe(first.generation)
    await supervisor.dispose()
  }, 15_000)

  test("keeps an unowned runtime warm, reuses it and reaps it after its idle timeout", async () => {
    await using tmp = await tmpdir("redcode-agent-runtime-idle-")
    const supervisor = createAgentRuntimeSupervisor()
    const input = {
      key: "codex:warm",
      reusable: true,
      executable: process.execPath,
      args: [path.resolve(import.meta.dir, "fixture/harness-process.ts"), "codex", path.join(tmp.path, "wire.jsonl")],
      directory: tmp.path,
      idleTimeoutMs: 100,
    }
    const first = supervisor.acquire({
      ...input,
      owner: "first",
      subscriber: { frame: () => {}, exit: () => {} },
    })
    await first.initialize(() => first.wire.request("initialize", {}, "codex").then(() => {}))
    await first.release()
    expect(supervisor.snapshot()[0]).toMatchObject({ owners: [], pid: first.wire.pid })
    expect(supervisor.snapshot()[0]?.idleUntil).toBeGreaterThan(Date.now())

    const second = supervisor.acquire({
      ...input,
      owner: "second",
      subscriber: { frame: () => {}, exit: () => {} },
    })
    expect(second.created).toBeFalse()
    expect(second.generation).toBe(first.generation)
    expect(second.wire.pid).toBe(first.wire.pid)
    await second.release()
    await until(
      () => supervisor.snapshot().length === 0,
      () => JSON.stringify(supervisor.snapshot()),
    )
    await supervisor.dispose()
  })

  test("clears Claude streamed message tracking on run cleanup after abnormal exit", () => {
    const claude = agentRuntime("claude")
    const current = { ...run("claude"), id: "run-cleanup-test" }
    claude.events({
      run: current,
      frame: { type: "stream_event", event: { type: "message_start", message: { id: "msg_1" } } },
    })
    expect(
      claude.events({
        run: current,
        frame: { type: "assistant", message: { id: "msg_1", content: [{ type: "text", text: "hello" }] } },
      }),
    ).toEqual([])
    claude.cleanup?.(current.id)
    expect(
      claude.events({
        run: current,
        frame: { type: "assistant", message: { id: "msg_1", content: [{ type: "text", text: "hello" }] } },
      }),
    ).toEqual([{ type: "text", text: "hello" }])
  })
})

describe("ACP client agent runtime", () => {
  test("initializes, opens a new session, sets model, and sends session/prompt + session/cancel", async () => {
    const adapter = agentRuntime("acp")
    const calls: Array<{ method: string; params: unknown; driver: string }> = []
    const sent: unknown[] = []
    const mockWire = {
      request: async (method: string, params: unknown, driver: string) => {
        calls.push({ method, params, driver })
        if (method === "initialize") {
          return {
            protocolVersion: 1,
            agentCapabilities: { loadSession: true, sessionCapabilities: { resume: {} } },
            agentInfo: { name: "mock-acp", version: "0.1.0" },
          }
        }
        if (method === "session/new") {
          return {
            sessionId: "acp-sess-1",
            models: { currentModelId: "default-model" },
            modes: { availableModes: [{ id: "plan", name: "Plan" }] },
          }
        }
        return {}
      },
      send: (frame: unknown) => sent.push(frame),
    } as unknown as Wire

    const acpRun = {
      ...run("acp"),
      id: "acp-run-1",
      nativeID: undefined,
      model: "custom-model",
      permissionMode: "plan" as const,
    }
    await adapter.initialize({ appVersion: "1.0.0", directory: acpRun.directory, run: acpRun, wire: mockWire })
    const opened = await adapter.open({ appVersion: "1.0.0", directory: acpRun.directory, run: acpRun, wire: mockWire })
    expect(opened).toEqual({ nativeID: "acp-sess-1", effectiveModel: "custom-model" })
    expect(calls.map((call) => call.method)).toEqual([
      "initialize",
      "session/new",
      "session/set_model",
      "session/set_mode",
    ])
    expect(calls.every((call) => call.driver === "acp")).toBeTrue()

    const prompted = await adapter.prompt({
      prompt: { id: "p-1", text: "Fix the bug" },
      run: { ...acpRun, nativeID: "acp-sess-1" },
      steer: false,
      turn: "",
      wire: mockWire,
    })
    expect(prompted.turn).toBeTruthy()
    expect(sent[0]).toMatchObject({
      jsonrpc: "2.0",
      id: prompted.turn,
      method: "session/prompt",
      params: {
        sessionId: "acp-sess-1",
        prompt: [{ type: "text", text: "Fix the bug" }],
      },
    })

    await adapter.interrupt({ run: { ...acpRun, nativeID: "acp-sess-1" }, turn: prompted.turn ?? "", wire: mockWire })
    expect(sent[1]).toEqual({
      jsonrpc: "2.0",
      method: "session/cancel",
      params: { sessionId: "acp-sess-1" },
    })
    adapter.cleanup?.(acpRun.id)
  })

  test("suppresses replay notifications during session/load and fails honestly when unsupported", async () => {
    const adapter = agentRuntime("acp")
    const acpRun = { ...run("acp"), id: "acp-load-run", nativeID: "existing-session" }
    let acceptedDuringLoad = true

    const loadWire = {
      request: async (method: string) => {
        if (method === "initialize") return { protocolVersion: 1, agentCapabilities: { loadSession: true } }
        if (method === "session/load") {
          acceptedDuringLoad = adapter.accepts({
            run: acpRun,
            turn: "",
            frame: {
              method: "session/update",
              params: {
                sessionId: "existing-session",
                update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "replayed" } },
              },
            },
          })
          return { models: { currentModelId: "loaded-model" } }
        }
        return {}
      },
      send: () => {},
    } as unknown as Wire

    await adapter.initialize({ appVersion: "1.0.0", directory: acpRun.directory, run: acpRun, wire: loadWire })
    const resumed = await adapter.open({
      appVersion: "1.0.0",
      directory: acpRun.directory,
      run: acpRun,
      wire: loadWire,
    })
    expect(acceptedDuringLoad).toBeFalse()
    expect(resumed).toEqual({ nativeID: "existing-session", effectiveModel: "loaded-model" })
    adapter.cleanup?.(acpRun.id)

    const noLoadWire = {
      request: async () => ({ protocolVersion: 1, agentCapabilities: {} }),
      send: () => {},
    } as unknown as Wire
    await adapter.initialize({ appVersion: "1.0.0", directory: acpRun.directory, run: acpRun, wire: noLoadWire })
    await expect(
      adapter.open({ appVersion: "1.0.0", directory: acpRun.directory, run: acpRun, wire: noLoadWire }),
    ).rejects.toThrow("does not support resuming or loading")
    adapter.cleanup?.(acpRun.id)
  })

  test("normalizes ACP updates, permissions, tool results, plan, and turn completion", () => {
    const adapter = agentRuntime("acp")
    const acpRun = { ...run("acp"), id: "acp-events-run", nativeID: "sess-1" }

    expect(
      adapter.accepts({
        run: acpRun,
        turn: "turn-1",
        frame: { method: "session/update", params: { sessionId: "foreign-sess", update: {} } },
      }),
    ).toBeFalse()

    expect(
      adapter.events({
        run: acpRun,
        turn: "turn-1",
        frame: {
          method: "session/update",
          params: {
            sessionId: "sess-1",
            update: { sessionUpdate: "agent_thought_chunk", content: { type: "text", text: "thinking" } },
          },
        },
      }),
    ).toEqual([{ type: "reasoning", text: "thinking" }])

    expect(
      adapter.events({
        run: acpRun,
        turn: "turn-1",
        frame: {
          method: "session/update",
          params: {
            sessionId: "sess-1",
            update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "hello" } },
          },
        },
      }),
    ).toEqual([{ type: "text", text: "hello" }])

    expect(
      adapter.events({
        run: acpRun,
        turn: "turn-1",
        frame: {
          method: "session/update",
          params: {
            sessionId: "sess-1",
            update: {
              sessionUpdate: "plan",
              entries: [
                { content: "Inspect tests", priority: "high", status: "in_progress" },
                { content: "Ship fix", priority: "medium", status: "pending" },
              ],
            },
          },
        },
      }),
    ).toEqual([
      {
        type: "todos",
        todos: [
          { id: "1", content: "Inspect tests", status: "in_progress" },
          { id: "2", content: "Ship fix", status: "pending" },
        ],
      },
    ])

    expect(
      adapter.events({
        run: acpRun,
        turn: "turn-1",
        frame: {
          method: "session/update",
          params: {
            sessionId: "sess-1",
            update: {
              sessionUpdate: "tool_call",
              toolCallId: "tc-1",
              name: "shell",
              title: "Run tests",
              status: "in_progress",
            },
          },
        },
      }),
    ).toEqual([{ type: "tool", id: "tc-1", name: "shell", title: "Run tests" }])

    expect(
      adapter.events({
        run: acpRun,
        turn: "turn-1",
        frame: {
          method: "session/update",
          params: {
            sessionId: "sess-1",
            update: {
              sessionUpdate: "tool_call_update",
              toolCallId: "tc-1",
              status: "completed",
              content: [{ type: "content", content: { type: "text", text: "ok" } }],
            },
          },
        },
      }),
    ).toEqual([{ type: "tool.result", id: "tc-1", status: "succeeded", output: "ok" }])

    const permissionFrame = {
      jsonrpc: "2.0",
      id: 42,
      method: "session/request_permission",
      params: {
        sessionId: "sess-1",
        toolCall: { toolCallId: "tc-2", title: "Write file", locations: [{ path: "/workspace/a.ts" }] },
        options: [
          { optionId: "once", kind: "allow_once", name: "Allow once" },
          { optionId: "always", kind: "allow_always", name: "Always allow" },
          { optionId: "reject", kind: "reject_once", name: "Reject" },
        ],
      },
    }
    const permEvents = adapter.events({ run: acpRun, turn: "turn-1", frame: permissionFrame })
    expect(permEvents).toEqual([
      {
        type: "request",
        frame: permissionFrame,
        key: "42",
        title: "Write file",
        detail: "/workspace/a.ts",
        questions: [],
        session: true,
        supported: true,
      },
    ])

    const replies: unknown[] = []
    const replyWire = { send: (frame: unknown) => replies.push(frame) } as unknown as Wire
    adapter.answer({
      answer: { request: "42", allow: true, session: true, answers: {} },
      item: {
        frame: permissionFrame,
        request: { id: "42", kind: "permission", title: "Write file", detail: "", questions: [], session: true },
      },
      wire: replyWire,
    })
    adapter.answer({
      answer: { request: "42", allow: false, answers: {} },
      item: {
        frame: permissionFrame,
        request: { id: "42", kind: "permission", title: "Write file", detail: "", questions: [], session: true },
      },
      wire: replyWire,
    })
    expect(replies).toEqual([
      { jsonrpc: "2.0", id: 42, result: { outcome: { outcome: "selected", optionId: "always" } } },
      { jsonrpc: "2.0", id: 42, result: { outcome: { outcome: "selected", optionId: "reject" } } },
    ])

    expect(
      adapter.events({
        run: acpRun,
        turn: "turn-1",
        frame: {
          jsonrpc: "2.0",
          id: "turn-1",
          result: { stopReason: "end_turn", usage: { inputTokens: 120, outputTokens: 45, cachedReadTokens: 20 } },
        },
      }),
    ).toEqual([
      {
        type: "completed",
        outcome: "completed",
        detail: undefined,
        metrics: [
          {
            identity: "turn:turn-1",
            tokens: { input: 120, output: 45, reasoning: null, cache: { read: 20, write: null } },
            cost: null,
            scope: "interaction",
            status: "succeeded",
          },
        ],
      },
    ])
    adapter.cleanup?.(acpRun.id)
  })
})

async function until(check: () => boolean, detail: () => string) {
  const deadline = Date.now() + 5000
  while (!check()) {
    if (Date.now() > deadline) throw new Error(`Runtime event did not arrive: ${detail()}`)
    await Bun.sleep(10)
  }
}
