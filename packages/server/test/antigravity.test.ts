import { describe, expect, test } from "bun:test"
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
import { AcpRuntimeProtocol } from "../src/agent-runtime/adapters/acp"
import type { Frame, Wire } from "../src/harness-wire"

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
  test("extracts OAuth URL from stdout prefix and rejects non-http protocols", () => {
    const url = "https://accounts.google.com/o/oauth2/v2/auth?client_id=test&state=xyz"
    expect(extractAntigravityAuthorizationUrl(`${ANTIGRAVITY_AUTH_STDOUT_PREFIX}${url}`)).toBe(url)
    expect(extractAntigravityAuthorizationUrl(`${ANTIGRAVITY_AUTH_STDOUT_PREFIX}javascript:alert(1)`)).toBeUndefined()
    expect(extractAntigravityAuthorizationUrl("random log line")).toBeUndefined()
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
      AntigravityAgentRuntime.answer({
        wire: mockWire,
        item: {
          frame: interactionFrame,
          request: {
            id: "req-q1",
            kind: "question",
            title: qEvents[0].title,
            detail: qEvents[0].detail,
            questions: qEvents[0].questions,
          },
        },
        answer: {
          request: "req-q1",
          allow: true,
          answers: { interaction_choice_1: "Production" },
        },
      })
      expect(sent.at(-1)).toEqual({
        jsonrpc: "2.0",
        id: "req-q1",
        result: { outcome: { outcome: "selected", optionId: "opt-prod" } },
      })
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
