import { describe, expect, test } from "bun:test"
import { Database } from "bun:sqlite"
import { createHarnessTasks } from "../src/harness-tasks"
import { createRunOverview } from "../src/harness-overview"
import { createHash } from "node:crypto"
import { Harness } from "@opencode/schema/harness"
import { AbsolutePath } from "@opencode/schema/schema"
import {
  antigravityCliTarget,
  parseAntigravityCliRelease,
  verifySha512,
} from "../src/agent-runtime/antigravity-installer"
import {
  ANTIGRAVITY_USAGE_MIN_VERSION,
  antigravityVersionAtLeast,
  parseAntigravityUsageLimits,
  parseAntigravityVersion,
} from "../src/agent-runtime/antigravity-usage"
import {
  ANTIGRAVITY_AUTH_STDOUT_PREFIX,
  AntigravityAgentRuntime,
  AntigravityRuntimeProtocol,
  extractAntigravityAuthorizationUrl,
} from "../src/agent-runtime/adapters/antigravity"
import { AcpAgentRuntime, AcpRuntimeProtocol } from "../src/agent-runtime/adapters/acp"
import { harnessCapabilities } from "../src/agent-runtime/adapter"
import { object, type Frame, type Wire } from "../src/harness-wire"

function makeRun(overrides?: Partial<Harness.Run>): Harness.Run {
  return {
    id: "agy-run-1",
    driver: "antigravity",
    directory: AbsolutePath.make("/workspace"),
    state: "starting",
    createdAt: "2026-12-12T00:00:00.000Z",
    queued: 0,
    capabilities: { interrupt: true, resume: true, steer: true },
    model: "gemini-3.5-pro",
    ...overrides,
  }
}

describe("antigravity installer manifest and verification", () => {
  test("maps targets and validates official release URLs + SHA-512", () => {
    expect(antigravityCliTarget("win32", "x64")).toBe("windows_amd64")
    expect(antigravityCliTarget("darwin", "arm64")).toBe("darwin_arm64")
    expect(antigravityCliTarget("linux", "x64", true)).toBe("linux_amd64_musl")

    const payload = new TextEncoder().encode("agy-binary")
    const sha512 = createHash("sha512").update(payload).digest("hex")

    const winRelease = parseAntigravityCliRelease(
      {
        version: "1.5.24",
        url: "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.24-1734000000/windows-x64/cli_windows_x64.exe",
        sha512,
      },
      "win32",
      "x64",
    )
    expect(winRelease).toEqual({
      version: "1.5.24",
      url: "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.24-1734000000/windows-x64/cli_windows_x64.exe",
      sha512,
      executableName: "agy.exe",
      format: "executable",
    })
    expect(verifySha512(payload, sha512)).toBeTrue()
    expect(verifySha512(payload, "0".repeat(128))).toBeFalse()

    // Reject untrusted download host
    expect(
      parseAntigravityCliRelease(
        {
          version: "1.5.24",
          url: "https://evil.example.com/windows-x64/cli_windows_x64.exe",
          sha512,
        },
        "win32",
        "x64",
      ),
    ).toBeNull()
  })
})

describe("antigravity usage limits parser", () => {
  test("parses versions and `agy usage --json` groups into Harness limits", () => {
    expect(parseAntigravityVersion("agy_acp_server_1.5.24")).toEqual([1, 5, 24])
    expect(antigravityVersionAtLeast("1.5.24", ANTIGRAVITY_USAGE_MIN_VERSION)).toBeTrue()
    expect(antigravityVersionAtLeast("1.5.10", ANTIGRAVITY_USAGE_MIN_VERSION)).toBeFalse()

    const stdout = JSON.stringify({
      status: "SUCCESS",
      command: {
        name: "usage",
        data: {
          groups: [
            {
              name: "Gemini",
              buckets: [
                {
                  id: "gemini-5h",
                  window: "5h",
                  remaining_fraction: 0.72,
                  reset_time: "2026-12-12T15:00:00Z",
                },
                {
                  id: "gemini-weekly",
                  window: "weekly",
                  remaining_fraction: 0.4,
                  reset_time: "2026-12-19T00:00:00Z",
                },
              ],
            },
          ],
        },
      },
    })

    const limits = parseAntigravityUsageLimits(stdout)
    expect(limits).toEqual([
      {
        window: "model",
        model: "Gemini · 5-hour",
        used: 28,
        resetsAt: "2026-12-12T15:00:00.000Z",
      },
      {
        window: "model",
        model: "Gemini · Weekly",
        used: 60,
        resetsAt: "2026-12-19T00:00:00.000Z",
      },
    ])
  })
})

describe("antigravity ACP runtime adapter", () => {
  function connection(id: string, version: string, resume: boolean | Frame, loadSession: boolean) {
    const run = makeRun({ id, nativeID: "session" })
    const sent: Frame[] = []
    const wire: Wire = {
      available: () => true,
      pid: 1,
      send: (frame) => {
        sent.push(frame)
      },
      request: async () => ({
        agentInfo: { version },
        agentCapabilities: { sessionCapabilities: { resume }, loadSession },
      }),
      close: async () => {},
    }
    return { appVersion: "1", directory: run.directory, run, wire, sent }
  }

  test("uses the connected CLI's steering and resume capabilities without leaking across runs", async () => {
    const adapter = AntigravityAgentRuntime
    for (const [id, version, resume, load, steer] of [
      ["old", "1.4.99", false, false, false],
      ["current", "agy_acp_server_1.5.0", {}, false, true],
      ["unknown", "", false, true, false],
    ] as const) {
      const input = connection(id, version, resume, load)
      await adapter.initialize(input)
      const features = harnessCapabilities(adapter, id)
      expect(features.steer).toBe(steer)
      expect(Harness.supports(features, Harness.Feature.steer)).toBe(steer)
      expect(features.resume).toBe(load || !!resume)
      expect(Harness.supports(features, Harness.Feature.resumeAfterRestart)).toBe(load || !!resume)
      if (!steer) {
        await expect(
          adapter.prompt({ ...input, steer: true, turn: "active", prompt: { id: "p", text: "wait" } }),
        ).rejects.toThrow("cannot steer")
        expect(input.sent).toHaveLength(0)
      }
      const acp = { ...input.run, id: "acp-" + id, driver: "acp" as const }
      await AcpAgentRuntime.initialize({ ...input, run: acp })
      expect(harnessCapabilities(AcpAgentRuntime, acp.id)).toMatchObject({ resume: load || !!resume, steer: false })
      AcpAgentRuntime.cleanup?.(acp.id)
    }
    expect(harnessCapabilities(adapter, "current").steer).toBeTrue()
    expect(harnessCapabilities(adapter, "old").steer).toBeFalse()
    for (const id of ["old", "current", "unknown"]) adapter.cleanup?.(id)
    expect(harnessCapabilities(adapter, "current").steer).toBeFalse()
  })

  test.each([true, false])("waits for both ACP replies when steering (original first: %p)", async (originalFirst) => {
    const input = connection("steering-" + originalFirst, "1.5.24", {}, true)
    const { run, sent } = input
    const adapter = AntigravityAgentRuntime
    await adapter.initialize(input)
    const first = await adapter.prompt({ ...input, steer: false, turn: "", prompt: { id: "a", text: "review" } })
    const turn = first.turn!
    const steer = await adapter.prompt({ ...input, steer: true, turn, prompt: { id: "b", text: "also test" } })
    expect(steer.turn).toBeUndefined()
    expect(sent.map((frame) => frame.method)).toEqual(["session/prompt", "session/prompt"])
    const reply = (index: number) =>
      adapter.events({ run, turn, frame: { id: sent[index]!.id!, result: { stopReason: "end_turn" } } })
    const early = originalFirst ? 0 : 1
    expect(reply(early).some((event) => event.type === "completed")).toBeFalse()
    expect(reply(early)).toEqual([])
    // An interim agent message or even the end of a tool call cannot finish the remaining prompt.
    for (const update of [
      { sessionUpdate: "tool_call", toolCallId: "sub", name: "invoke_subagent", status: "in_progress" },
      { sessionUpdate: "agent_message_chunk", content: { type: "text", text: "Still working" } },
      { sessionUpdate: "tool_call_update", toolCallId: "sub", status: "completed" },
    ]) {
      const frame = { method: "session/update", params: { sessionId: run.nativeID, update } }
      const events = adapter.events({ run, turn, frame })
      expect(events.length).toBeGreaterThan(0)
      expect(events.some((event) => event.type === "completed")).toBeFalse()
    }
    expect(reply(1 - early)).toMatchObject([{ type: "completed", outcome: "completed" }])
    adapter.cleanup?.(run.id)
  })

  test("a native subagent call can outlive a turn without other sessions or interim messages settling it", () => {
    using db = new Database(":memory:")
    db.exec(
      "CREATE TABLE prompt(run TEXT,status TEXT); CREATE TABLE harness_delegation(child TEXT,parent TEXT,driver TEXT)",
    )
    const tasks = createHarnessTasks(db)
    const overview = createRunOverview(db)
    const run = makeRun({ nativeID: "session", state: "ready" })
    const row = () => overview([run], () => []).activity[0]
    const observe = (update: Frame, sessionId = "session") =>
      tasks.observe(run, { method: "session/update", params: { sessionId, update } })
    const started = {
      sessionUpdate: "tool_call",
      name: "invoke_subagent",
      toolCallId: "worker",
      status: "in_progress",
      title: "Writer",
    }
    const done = { sessionUpdate: "tool_call_update", toolCallId: "worker", status: "completed" }
    observe(started, "foreign")
    observe({ ...started, name: "read_file" })
    expect(tasks.list(run.id)).toHaveLength(0)
    observe(started)
    observe({ sessionUpdate: "agent_message_chunk", content: { type: "text", text: "Writing" } })
    observe(done, "foreign")
    expect(row()).toMatchObject({ working: true, activeTasks: 1 })
    expect(tasks.list(run.id)[0]).toMatchObject({ kind: "agent", status: "running", title: "Subagent call · Writer" })
    observe(done)
    observe(started)
    expect(row()).toMatchObject({ working: false, activeTasks: 0 })
    expect(tasks.list(run.id)[0].status).toBe("succeeded")
  })

  test("only accepts Google HTTPS authorization URLs emitted by agy", () => {
    const url = "https://accounts.google.com/o/oauth2/v2/auth?client_id=test&state=xyz"
    expect(extractAntigravityAuthorizationUrl(`${ANTIGRAVITY_AUTH_STDOUT_PREFIX}${url}`)).toBe(url)
    expect(extractAntigravityAuthorizationUrl(`${ANTIGRAVITY_AUTH_STDOUT_PREFIX}javascript:alert(1)`)).toBeUndefined()
    for (const invalid of ["http://accounts.google.com", "https://accounts.google.com.example.org", "https://user@accounts.google.com", "https://accounts.google.com:8080"]) {
      expect(extractAntigravityAuthorizationUrl(ANTIGRAVITY_AUTH_STDOUT_PREFIX + invalid)).toBeUndefined()
    }
    expect(extractAntigravityAuthorizationUrl("random log line")).toBeUndefined()
  })

  test("only a bound desktop bridge is declared eager on supported agy sessions and resumes", async () => {
    for (const [version, bound, eager] of [["1.5.25", true, false], ["1.5.26", false, false], ["1.5.26", true, true]] as const) {
      const calls: Frame[] = []
      const run = makeRun({ id: crypto.randomUUID(), model: undefined })
      const wire: Wire = {
        pid: 1,
        available: () => true,
        send: () => {},
        close: async () => {},
        request: async (method, params) => {
          if (method === "initialize") return {
            agentInfo: { version },
            agentCapabilities: { mcpCapabilities: { http: true }, sessionCapabilities: { resume: {} } },
          }
          calls.push(params)
          return { sessionId: "agy" }
        },
      }
      const input = {
        run, wire, directory: run.directory, appVersion: "0.94.3",
        mcpServers: [{ name: "docs" }, { name: "redcode_computer_use", type: "http" }],
        computerUse: bound ? { tools: [], call: async () => {}, close: async () => {} } : undefined,
      }
      try {
        await AntigravityAgentRuntime.initialize(input)
        await AntigravityAgentRuntime.open(input)
        await AntigravityAgentRuntime.open({ ...input, run: { ...run, nativeID: "agy" } })
        const expected = eager ? { antigravity: { eagerMcpServers: ["redcode_computer_use"] } } : undefined
        expect(calls.map((params) => params._meta)).toEqual([expected, expected])
      } finally {
        AntigravityAgentRuntime.cleanup?.(run.id)
      }
    }
  })

  test("initializes with systemPrompt.append meta, selects model/mode, and handles interaction_* questions + security warnings", async () => {
    const calls: Array<{ method: string; params: Frame; driver: Harness.Driver }> = []
    const sent: Frame[] = []
    const mockWire: Wire = {
      pid: 1234,
      available: () => true,
      send: (frame) => {
        sent.push(frame)
      },
      request: async (method, params, driver) => {
        calls.push({ method, params, driver })
        if (method === "initialize") {
          return {
            protocolVersion: 1,
            agentInfo: { name: "antigravity", version: "1.5.24" },
            agentCapabilities: {
              loadSession: true,
              sessionCapabilities: { resume: {} },
              _meta: { antigravity: { systemPrompt: { append: true } } },
            },
            authMethods: [{ id: "oauth-personal" }],
          }
        }
        if (method === "session/new") {
          return {
            sessionId: "agy-sess-99",
            models: {
              currentModelId: "gemini-3.5-flash",
              availableModels: [
                { modelId: "gemini-3.5-flash", name: "Gemini 3.5 Flash" },
                { modelId: "gemini-3.5-pro", name: "Gemini 3.5 Pro" },
              ],
            },
            modes: {
              availableModes: [
                { id: "default", name: "Default" },
                { id: "plan", name: "Plan" },
              ],
            },
          }
        }
        return {}
      },
      close: async () => {},
    }

    const run = makeRun({ permissionMode: "plan" })
    const init = await AntigravityRuntimeProtocol.initialize(mockWire, "1.0.0")
    expect(init.supportsPromptSteering).toBeTrue()
    expect(init.openModelAccess).toBeTrue()
    expect(init.antigravitySystemPromptAppend).toBeTrue()
    expect(init.authMethodIds).toEqual(["oauth-personal"])

    await AntigravityAgentRuntime.initialize({
      appVersion: "1.0.0",
      directory: run.directory,
      run,
      wire: mockWire,
    })
    const opened = await AntigravityAgentRuntime.open({
      appVersion: "1.0.0",
      directory: run.directory,
      run,
      wire: mockWire,
    })
    expect(opened).toEqual({ nativeID: "agy-sess-99", effectiveModel: "gemini-3.5-pro" })
    expect(calls.some((c) => c.method === "session/set_model")).toBeTrue()
    expect(calls.some((c) => c.method === "session/set_mode")).toBeTrue()
    const newCall = calls.find((c) => c.method === "session/new")
    expect(newCall?.params._meta).toBeDefined()

    // Interactive question (`interaction_*`) routes as kind=question
    const interactionFrame: Frame = {
      jsonrpc: "2.0",
      id: "req-q1",
      method: "session/request_permission",
      params: {
        sessionId: "agy-sess-99",
        toolCall: {
          toolCallId: "interaction_choice_1",
          title: "Choose deployment target",
          rawInput: { question: "Which target should be used?" },
        },
        options: [
          { optionId: "opt-staging", name: "Staging" },
          { optionId: "opt-prod", name: "Production" },
        ],
      },
    }
    const qEvents = AntigravityAgentRuntime.events({
      run: { ...run, nativeID: "agy-sess-99" },
      turn: "turn-1",
      frame: interactionFrame,
    })
    expect(qEvents).toHaveLength(1)
    expect(qEvents[0]?.type).toBe("request")
    if (qEvents[0]?.type === "request") {
      expect(qEvents[0].questions).toHaveLength(1)
      expect(qEvents[0].questions[0]?.options).toEqual(["Staging", "Production"])
      const item = {
        frame: interactionFrame,
        request: {
          id: "req-q1",
          kind: "question" as const,
          title: qEvents[0].title,
          detail: qEvents[0].detail,
          questions: qEvents[0].questions,
        },
      }
      const choose = (answers: Record<string, string>) =>
        AntigravityAgentRuntime.answer({
          wire: mockWire,
          item,
          answer: { request: "req-q1", allow: true, answers },
        })
      expect(() => choose({ interaction_choice_1: "Prod" })).toThrow("Choose one")
      expect(() => choose({ interaction_choice_1: "unknown" })).toThrow("Choose one")
      expect(() => choose({ unrelated: "Staging" })).toThrow("Choose one")
      expect(sent).toHaveLength(0)
      choose({ unrelated: "Staging", interaction_choice_1: "Production" })
      expect(sent.at(-1)).toEqual({
        jsonrpc: "2.0",
        id: "req-q1",
        result: { outcome: { outcome: "selected", optionId: "opt-prod" } },
      })
      item.frame = {
        ...interactionFrame,
        params: {
          ...object(interactionFrame.params),
          options: [
            { optionId: "a", name: "Yes" },
            { optionId: "b", name: "Yes" },
          ],
        },
      }
      expect(() => choose({ interaction_choice_1: "Yes" })).toThrow("Choose one")
      choose({ interaction_choice_1: "2. Yes" })
      expect(sent.at(-1)?.result).toEqual({ outcome: { outcome: "selected", optionId: "b" } })
      choose({ interaction_choice_1: "b" })
      expect(sent.at(-1)?.result).toEqual({ outcome: { outcome: "selected", optionId: "b" } })
      item.frame.params = {
        ...object(item.frame.params),
        options: [{ optionId: "1", name: "2" }, { optionId: "2", name: "3" }],
      }
      choose({ interaction_choice_1: "2" })
      expect(sent.at(-1)?.result).toEqual({ outcome: { outcome: "selected", optionId: "1" } })
    }

    // Enriched ACP approval cards extract real command, cwd, file path, and agy.security.warning
    const detail = AcpRuntimeProtocol.permissionDetail({
      toolCall: {
        toolCallId: "call-1",
        title: "Run command",
        locations: [{ path: "src/index.ts", line: 42 }],
        rawInput: { command: "rm -rf dist", cwd: "/workspace" },
      },
      options: [
        {
          optionId: "allow",
          kind: "allow_once",
          _meta: { "agy.security.warning": "Destructive filesystem operation" },
        },
      ],
    })
    expect(detail).toContain("$ rm -rf dist")
    expect(detail).toContain("cwd: /workspace")
    expect(detail).toContain("src/index.ts:42")
    expect(detail).toContain("Warning: Destructive filesystem operation")

    AntigravityAgentRuntime.cleanup?.(run.id)
  })
})
