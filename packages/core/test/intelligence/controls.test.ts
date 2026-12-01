import { expect, test } from "bun:test"
import { Effect, Exit } from "effect"
import { IntelligenceEvaluation } from "@opencode/core/intelligence/evaluation"
import { IntelligenceVerification } from "@opencode/core/intelligence/verification"
import { IntelligenceLearning } from "@opencode/core/intelligence/learning"
import { IntelligenceClassification } from "@opencode/core/intelligence/classification"
import { SessionContextCuration } from "@opencode/core/session/context-curation"
import { SessionMessage } from "@opencode/core/session/message"
import { CodeModeCatalog } from "@opencode/core/codemode/catalog"
import type { Tool } from "@opencode/core/tool"
import { user, tool, evaluation } from "./fixtures"

const marker = () =>
  SessionMessage.Synthetic.make({
    type: "synthetic",
    id: SessionMessage.ID.make("msg_verify"),
    text: "verify",
    metadata: { [IntelligenceVerification.KEY]: { userID: "msg_request" } },
    time: user("msg_request").time,
  })

test("observation data cannot guide tools, route or response repair", () => {
  const record = evaluation({
    mode: "observe",
    answers: {
      work_route: {
        type: "choice",
        choice: "external_operation",
        confidence: 1,
        probabilities: { external_operation: 1 },
      },
      tool_namespace: { type: "choice", choice: "deploy", confidence: 1, probabilities: { deploy: 1 } },
    },
  })
  expect(IntelligenceClassification.workRoute(record)).toBeUndefined()
  expect(IntelligenceClassification.toolNamespace(record)).toBeUndefined()
  expect(IntelligenceClassification.recommendations(record)).toEqual([])
  expect(
    Effect.runSyncExit(
      IntelligenceEvaluation.requireReview({ enabled: true, reasoning: "observe", onboarding: "completed" }, record),
    )._tag,
  ).toBe("Success")
})

test("session override wins over the saved mode without changing the saved settings", () => {
  const settings = {
    enabled: true,
    reasoning: "dual" as const,
    onboarding: "completed" as const,
    sessionReasoning: "single" as const,
  }
  expect(IntelligenceEvaluation.reasoning(settings)).toEqual({ reasoning: "single", source: "session" })
  expect(settings.reasoning).toBe("dual")
})

test("durable verification permits inspection then synthesis and new input supersedes it", () => {
  expect(IntelligenceVerification.state([user("msg_request"), marker()])).toMatchObject({ pending: true, remaining: 2 })
  const inspected = [user("msg_request"), marker(), tool("msg_read", "read", {})]
  expect(IntelligenceVerification.state(inspected)).toMatchObject({ pending: true, remaining: 1 })
  expect(IntelligenceVerification.state([...inspected, tool("msg_done", "read", {})])).toMatchObject({
    pending: false,
    remaining: 0,
  })
  expect(
    IntelligenceVerification.state([
      user("msg_request"),
      marker(),
      { ...tool("msg_answer", "read", {}), content: [{ type: "text", text: "Confirmed" }] },
    ])?.pending,
  ).toBe(false)
  expect(
    IntelligenceVerification.state([
      ...inspected,
      { ...tool("msg_failed", "read", {}), error: { type: "aborted", message: "Interrupted" } },
    ])?.pending,
  ).toBe(false)
  expect(IntelligenceVerification.state([user("msg_request"), marker(), user("msg_new")])).toBeUndefined()
})

test("malformed or unrelated verification metadata cannot admit a Step", () => {
  for (const payload of [null, [], "msg_request", { userID: 3 }, { userID: "invalid" }, { userID: "msg_other" }]) {
    const invalid = { ...marker(), metadata: { [IntelligenceVerification.KEY]: payload } }
    expect(IntelligenceVerification.state([user("msg_request"), invalid])).toBeUndefined()
  }
})

test("verification denies invasive tools at execution, not just in listings", () => {
  const calls: string[] = []
  const snapshot: Tool.Snapshot = {
    definitions: [],
    execute: (input) =>
      Effect.sync(() => {
        calls.push(input.call.name)
        return { content: [] }
      }),
  }
  const restricted = IntelligenceVerification.restrict(snapshot)
  for (const name of ["bash", "shell", "execute", "mcp_write", "edit", "goal_complete", "subagent"]) {
    const exit = Effect.runSyncExit(
      restricted.execute({
        sessionID: "ses_fixture",
        agent: "build",
        messageID: "msg_fixture",
        call: { id: "call", name, input: {} },
      } as Parameters<Tool.Snapshot["execute"]>[0]),
    )
    expect(Exit.isFailure(exit)).toBe(true)
  }
  expect(calls).toEqual([])
})

test("verification synthesis denies even read-only tools at execution", () => {
  const calls: string[] = []
  const snapshot: Tool.Snapshot = {
    definitions: [],
    execute: (input) =>
      Effect.sync(() => {
        calls.push(input.call.name)
        return { content: [] }
      }),
  }
  const restricted = IntelligenceVerification.restrict(snapshot, true)
  expect(restricted.definitions).toEqual([])
  for (const name of ["read", "glob", "grep", "session_history", "shell", "edit"]) {
    expect(
      Exit.isFailure(
        Effect.runSyncExit(
          restricted.execute({
            sessionID: "ses_fixture",
            agent: "build",
            messageID: "msg_fixture",
            call: { id: "call", name, input: {} },
          } as Parameters<Tool.Snapshot["execute"]>[0]),
        ),
      ),
    ).toBe(true)
  }
  expect(calls).toEqual([])
})

test("curation preserves calls/results together, live requests and edit evidence without changing originals", () => {
  const messages = [
    user("msg_old"),
    tool("msg_read", "read", {}),
    tool("msg_edit", "edit", {}),
    user("msg_middle"),
    tool("msg_recent", "read", {}),
    user("msg_latest"),
  ]
  const original = JSON.stringify(messages)
  const record = evaluation({
    operation: "context_curation",
    answers: {
      msg_read: { type: "noul", noul: 0.99 },
      msg_edit: { type: "noul", noul: 1 },
      msg_recent: { type: "noul", noul: 1 },
      msg_latest: { type: "noul", noul: 1 },
    },
  })
  const curated = SessionContextCuration.apply(messages, record)
  expect(curated.omitted.map((item) => String(item.messageID))).toEqual(["msg_read"])
  expect(curated.messages.map((message) => String(message.id))).toEqual([
    "msg_old",
    "msg_edit",
    "msg_middle",
    "msg_recent",
    "msg_latest",
  ])
  expect(JSON.stringify(messages)).toBe(original)
  expect(SessionContextCuration.apply(messages, { ...record, mode: "observe" }).messages).toBe(messages)
})

test("uncertain curation keeps the original model window", () => {
  const messages = [user("msg_old"), tool("msg_read", "read", {}), user("msg_mid"), user("msg_new")]
  expect(
    SessionContextCuration.apply(messages, evaluation({ answers: { msg_read: { type: "noul", noul: 0.8 } } })).omitted,
  ).toEqual([])
})

test("curation caps the newest older read-only blocks and keeps their original order", () => {
  const reads = Array.from({ length: 17 }, (_, index) => tool(`msg_read_${index}`, "read", {}))
  const edit = tool("msg_edit", "edit", {})
  const rejected = [
    tool("msg_long", "read", {}, { output: "é".repeat(1_200) }),
    tool("msg_pending", "read", {}, { pending: true }),
    { ...edit, content: [...reads[0]!.content, ...edit.content] },
  ]
  const old = [user("msg_old"), ...reads, ...rejected]
  expect(SessionContextCuration.candidates(old)).toEqual([])
  expect(
    SessionContextCuration.candidates([
      ...old,
      user("msg_previous"),
      tool("msg_protected", "read", {}),
      user("msg_newest"),
      tool("msg_current", "read", {}),
    ]),
  ).toEqual(reads.slice(-12))
})

test("learning remains a proposal tied to both evidence artifacts and rejects ineffective repair", () => {
  const before = evaluation()
  const after = evaluation({ id: "eval_after", candidateID: "msg_revised", decision: "accepted", created: 2 })
  expect(IntelligenceLearning.candidate(before, after)).toMatchObject({
    status: "proposed",
    evaluations: ["eval_before", "eval_after"],
  })
  expect(IntelligenceLearning.candidate(before, { ...after, mode: "observe" })).toBeUndefined()
  expect(IntelligenceLearning.candidate(before, { ...after, candidateID: before.candidateID })).toBeUndefined()
  expect(IntelligenceLearning.candidate(before, { ...after, decision: "inconclusive" })).toBeUndefined()
})

test("semantic namespace ranking preserves the full namespace inventory and pinned discovery", () => {
  const catalog = {
    tools: ["alpha", "omega"].map((name) => ({
      type: "namespace" as const,
      name,
      tools: Array.from({ length: 20 }, (_, index) => ({
        type: "tool" as const,
        name: `tool${index}`,
        description: "Inspect evidence",
        signature: `${name}.tool${index}(): string`,
      })),
    })),
  }
  const baseline = CodeModeCatalog.summarize(catalog, { budget: 36 })
  const preferred = CodeModeCatalog.summarize(catalog, { budget: 36, preferred: ["omega"] })
  expect(preferred.total).toBe(baseline.total)
  expect(preferred.namespaces.map((namespace) => namespace.name)).toEqual(["alpha", "omega"])
  expect(preferred.namespaces.find((namespace) => namespace.name === "omega")!.entries.length).toBeGreaterThan(0)
})
