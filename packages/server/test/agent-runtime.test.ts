import { describe, expect, test } from "bun:test"
import { Harness } from "@opencode/schema/harness"
import { AbsolutePath } from "@opencode/schema/schema"
import path from "node:path"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { agentRuntime, agentRuntimes } from "../src/agent-runtime/registry"
import { harnessCapabilities } from "../src/agent-runtime/adapter"
import { createAgentRuntimeSupervisor } from "../src/agent-runtime/supervisor"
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
    expect(agentRuntimes().map((adapter) => adapter.driver).sort()).toEqual(["claude", "codex"])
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
    await expect(agentRuntime("codex").open({ appVersion: "test", directory: runtime.directory, run: runtime, wire }))
      .rejects.toThrow("different thread identity")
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
      await expect(agentRuntime("codex").open({ appVersion: "test", directory: runtime.directory, run: runtime, wire }))
        .rejects.toThrow(message)
    }
  })
})

describe("agent runtime event normalization", () => {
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
          message: { content: [{ type: "text", text: "done" }, { type: "tool_use", name: "Bash" }] },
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
    await until(() => supervisor.snapshot().length === 0, () => JSON.stringify(supervisor.snapshot()))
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

async function until(check: () => boolean, detail: () => string) {
  const deadline = Date.now() + 5000
  while (!check()) {
    if (Date.now() > deadline) throw new Error(`Runtime event did not arrive: ${detail()}`)
    await Bun.sleep(10)
  }
}
