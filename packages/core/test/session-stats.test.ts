import { describe, expect } from "bun:test"
import { Agent } from "@opencode/schema/agent"
import { Model } from "@opencode/schema/model"
import { Money } from "@opencode/schema/money"
import { Project } from "@opencode/schema/project"
import { Provider } from "@opencode/schema/provider"
import { Session } from "@opencode/schema/session"
import { SessionEvent } from "@opencode/schema/session-event"
import { SessionMessage } from "@opencode/schema/session-message"
import { AbsolutePath } from "@opencode/core/schema"
import { Bus } from "@opencode/core/bus"
import { Database } from "@opencode/core/database/database"
import { WorktreeTable } from "@opencode/core/worktree/sql"
import { ProjectTable } from "@opencode/core/project/sql"
import { SessionMessageTable, SessionTable } from "@opencode/core/session/sql"
import { IntelligenceEvaluationTable } from "@opencode/core/intelligence/sql"
import { SessionStore } from "@opencode/core/session/store"
import { SessionStats } from "@opencode/core/session/stats"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { DateTime, Effect, Schema } from "effect"
import { TestClock } from "effect/testing"
import { testEffect } from "./lib/effect"

const it = testEffect(
  AppNodeBuilder.build(LayerNode.group([Database.node, Bus.node, SessionStore.node]), [
    Bus.node.replace(Bus.configured({ persist: true })),
  ]),
)
const projectID = Project.ID.make("stats-project")
const otherProjectID = Project.ID.make("stats-other-project")
const sessionID = Session.ID.make("ses_stats_root")
const childID = Session.ID.make("ses_stats_child")
const forkID = Session.ID.make("ses_stats_fork")
const usageOnlyID = Session.ID.make("ses_stats_usage_only")
const otherSessionID = Session.ID.make("ses_stats_other")
const encodeMessage = Schema.encodeSync(SessionMessage.Info)

describe("SessionStats", () => {
  it.effect("pages unique conversations with matching responses without reading transcripts", () =>
    Effect.gen(function* () {
      const db = (yield* Database.Service).db
      yield* db
        .insert(ProjectTable)
        .values({ id: projectID, name: "paging", worktree: AbsolutePath.make("/paging"), sandboxes: [] })
        .run()
        .pipe(Effect.orDie)
      const ids = Array.from({ length: 51 }, (_, i) => Session.ID.make("ses_paging_" + String(i).padStart(2, "0")))
      yield* db
        .insert(SessionTable)
        .values(ids.map((id) => ({ id, project_id: projectID, slug: id, directory: "/paging", version: "test" })))
        .run()
        .pipe(Effect.orDie)
      const at = Date.UTC(2026, 0, 2)
      const messages = ids.flatMap((id) =>
        [1, 2].map((seq) => messageRow(id, seq, assistant("msg_" + id + "_" + seq, at, []))),
      )
      yield* db.insert(SessionMessageTable).values(messages).run().pipe(Effect.orDie)
      const filter = { providerID: "anthropic", modelID: "sonnet", from: at, to: at + 1, project: projectID }
      const first = yield* SessionStats.modelSessions(filter)
      expect(first.data).toHaveLength(50)
      expect(first.next).toBeDefined()
      const second = yield* SessionStats.modelSessions({ ...filter, before: first.next })
      expect(second.next).toBeUndefined()
      expect([...first.data, ...second.data].map((session) => session.id).sort()).toEqual(ids)
    }),
  )

  it.effect("aggregates activity and tool reliability without reading message payloads outside the range", () =>
    Effect.gen(function* () {
      const db = (yield* Database.Service).db
      yield* db
        .insert(ProjectTable)
        .values([
          { id: projectID, worktree: AbsolutePath.make("/stats"), name: "stats", sandboxes: [] },
          { id: otherProjectID, worktree: AbsolutePath.make("/other"), name: "other", sandboxes: [] },
        ])
        .run()
        .pipe(Effect.orDie)
      yield* db
        .insert(SessionTable)
        .values([
          { id: sessionID, project_id: projectID, slug: "root", directory: "/stats", version: "test" },
          {
            id: childID,
            project_id: projectID,
            parent_id: sessionID,
            slug: "child",
            directory: "/stats/trees/feature/packages/app",
            version: "test",
          },
          {
            id: forkID,
            project_id: projectID,
            fork_session_id: sessionID,
            slug: "fork",
            directory: "/stats/trees/feature-old",
            version: "test",
            time_created: Date.UTC(2026, 0, 4),
          },
          { id: usageOnlyID, project_id: projectID, slug: "usage", directory: "/stats", version: "test" },
          { id: otherSessionID, project_id: otherProjectID, slug: "other", directory: "/other", version: "test" },
        ])
        .run()
        .pipe(Effect.orDie)
      yield* db
        .insert(SessionMessageTable)
        .values([
          messageRow(
            sessionID,
            1,
            SessionMessage.User.make({
              id: SessionMessage.ID.make("msg_stats_user"),
              type: "user",
              text: "hello",
              time: { created: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 9)) },
            }),
          ),
          messageRow(
            sessionID,
            2,
            assistant("msg_stats_assistant", Date.UTC(2026, 0, 2, 10), [
              SessionMessage.AssistantTool.make({
                type: "tool",
                id: "call_read",
                name: "read",
                state: SessionMessage.ToolStateCompleted.make({
                  status: "completed",
                  input: {},
                  content: [{ type: "text", text: "ok" }],
                }),
                time: {
                  created: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10)),
                  ran: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10, 0, 1)),
                  completed: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10, 0, 1, 250)),
                },
              }),
              SessionMessage.AssistantTool.make({
                type: "tool",
                id: "call_edit",
                name: "edit",
                state: SessionMessage.ToolStateError.make({
                  status: "error",
                  input: {},
                  error: { type: "tool", message: "failed" },
                }),
                time: {
                  created: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10)),
                  completed: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10, 0, 2)),
                },
              }),
              SessionMessage.AssistantTool.make({
                type: "tool",
                id: "call_pending",
                name: "pending",
                state: SessionMessage.ToolStateRunning.make({ status: "running", input: {}, metadata: {} }),
                time: { created: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10)) },
              }),
            ]),
          ),
          messageRow(childID, 1, assistant("msg_stats_child", Date.UTC(2026, 0, 3, 10), [], "large", 2)),
          messageRow(
            forkID,
            1,
            SessionMessage.User.make({
              id: SessionMessage.ID.make("msg_stats_fork_copied_user"),
              type: "user",
              text: "copied",
              time: { created: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 9)) },
            }),
          ),
          messageRow(
            forkID,
            2,
            assistant("msg_stats_fork_copied_assistant", Date.UTC(2026, 0, 2, 10), [
              SessionMessage.AssistantTool.make({
                type: "tool",
                id: "call_copied",
                name: "copied",
                state: SessionMessage.ToolStateCompleted.make({
                  status: "completed",
                  input: {},
                  content: [{ type: "text", text: "copied" }],
                }),
                time: {
                  created: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10)),
                  completed: DateTime.makeUnsafe(Date.UTC(2026, 0, 2, 10, 0, 1)),
                },
              }),
            ]),
          ),
          messageRow(forkID, 3, assistant("msg_stats_fork_new", Date.UTC(2026, 0, 5, 10), [], "fork-new")),
          messageRow(sessionID, 3, assistant("msg_stats_outside", Date.UTC(2025, 11, 31, 10), [])),
          messageRow(usageOnlyID, 1, assistant("msg_stats_usage_only", Date.UTC(2025, 11, 30, 10), [])),
          messageRow(otherSessionID, 1, assistant("msg_stats_other", Date.UTC(2020, 0, 1, 10), [])),
        ])
        .run()
        .pipe(Effect.orDie)
      // Publish through the real Bus so the stored event type is whatever the
      // writer persists rather than a string the test assumes.
      const bus = yield* Bus.Service
      yield* TestClock.setTime(Date.UTC(2026, 0, 2, 10, 0, 3))
      yield* bus.publish(SessionEvent.UsageRecorded, {
        sessionID,
        source: "title",
        cost: Money.USD.make(0.5),
        tokens: { input: 1, output: 1, reasoning: 1, cache: { read: 1, write: 1 } },
      })
      yield* bus.publish(SessionEvent.UsageRecorded, {
        sessionID: usageOnlyID,
        source: "compaction",
        cost: Money.USD.make(0.25),
        tokens: { input: 2, output: 2, reasoning: 2, cache: { read: 2, write: 2 } },
      })

      const stats = yield* SessionStats.get({
        from: Date.UTC(2026, 0, 1),
        to: Date.UTC(2026, 1, 1),
        timezone: "UTC",
        tools: "detail",
        series: "daily",
      })

      expect(stats.sessions).toBe(2)
      expect(stats.subagents).toBe(1)
      expect(stats.prompts).toBe(1)
      expect(stats.steps).toBe(3)
      expect(stats.tokens).toEqual({ input: 43, output: 23, reasoning: 11, cache: { read: 19, write: 7 } })
      expect(stats.cost).toBe(Money.USD.make(6.75))
      expect(stats.costCoverage.legacy).toBe(5)
      expect(stats.tools).toMatchObject({
        mode: "detail",
        totals: { calls: 3, succeeded: 1, failed: 1, unfinished: 1 },
      })
      expect(stats.activity).toEqual([
        { date: "2026-01-02", steps: 1 },
        { date: "2026-01-03", steps: 1 },
        { date: "2026-01-05", steps: 1 },
      ])
      expect(
        stats.series?.filter((point) => point.steps > 0 || point.cost > 0).map((point) => [point.date, point.cost]),
      ).toEqual([
        ["2026-01-02", Money.USD.make(2.25)],
        ["2026-01-03", Money.USD.make(3)],
        ["2026-01-05", Money.USD.make(1.5)],
      ])
      expect(stats.series).toHaveLength(31)
      // The root has both a user prompt and an assistant step. The next day only a child ran.
      expect(stats.series?.filter((point) => point.sessions).map((point) => [point.date, point.sessions])).toEqual([
        ["2026-01-02", 1],
        ["2026-01-05", 1],
      ])
      expect(stats.series?.find((point) => point.date === "2026-01-03")?.sessions).toBe(0)
      expect(stats.series?.find((point) => point.date === "2026-01-04")).toMatchObject({
        sessions: 0,
        steps: 0,
        cost: 0,
        costCoverage: { reported: 0, estimated: 0, unknown: 0, legacy: 0 },
      })
      expect(stats.series?.reduce((sum, point) => sum + point.cost, 0)).toBe(stats.cost)
      expect(stats.series?.reduce((sum, point) => sum + point.tokens.input, 0)).toBe(stats.tokens.input)
      expect(stats.series?.reduce((sum, point) => sum + point.steps, 0)).toBe(stats.steps)
      expect(stats.streak).toBe(2)
      expect(stats.models.map((model) => String(model.model.id))).toEqual(["large", "sonnet", "fork-new"])
      const scope = { from: Date.UTC(2026, 0, 1), to: Date.UTC(2026, 1, 1), project: projectID, providerID: "anthropic" }
      const matching = (modelID: string, change: Partial<Parameters<typeof SessionStats.modelSessions>[0]> = {}) =>
        SessionStats.modelSessions({ ...scope, modelID, ...change }).pipe(Effect.map(page => page.data.map(row => row.id)))
      expect(yield* matching("large")).toEqual([childID])
      expect(yield* matching("sonnet")).toEqual([sessionID])
      expect(yield* matching("fork-new")).toEqual([forkID])
      expect(yield* matching("large", { project: otherProjectID })).toEqual([])
      expect(yield* matching("large", { scopeDirectory: "/other-folder" })).toEqual([])
      const tree = "/stats/trees/feature"
      yield* db.insert(WorktreeTable).values({ project_id: projectID, directory: AbsolutePath.make(tree) }).run().pipe(Effect.orDie)
      const store = yield* SessionStore.Service
      const recent = yield* store.list({ project: projectID, worktree: AbsolutePath.make(tree), limit: 50 })
      expect(recent.map(session => session.id)).toEqual([childID])
      const worktreeReport = yield* SessionStats.get({ ...scope, projectID, worktree: tree })
      expect(worktreeReport.range.worktree).toBe(tree)
      expect(worktreeReport.steps).toBe(1)
      expect(yield* matching("large", { worktree: tree })).toEqual([childID])
      expect(yield* matching("large", { worktree: "/stats" })).toEqual([])
      expect(yield* matching("fork-new", { worktree: tree })).toEqual([])
      expect(yield* matching("fork-new", { worktree: "/stats" })).toEqual([forkID])
      const folderReport = yield* SessionStats.get({ projectID, scopeDirectory: "/other-folder", tools: "none" })
      expect(folderReport.range.scopeDirectory).toBe("/other-folder")
      expect(folderReport.steps).toBe(0)
      expect(yield* matching("large", { providerID: "other" })).toEqual([])
      expect(yield* matching("large", { variant: "other" })).toEqual([])
      expect(yield* matching("large", { to: Date.UTC(2026, 0, 3, 10) })).toEqual([])
      expect(yield* matching("large", { before: childID })).toEqual([])
      expect(stats.tools.mode).toBe("detail")
      if (stats.tools.mode !== "detail") throw new Error("Expected detailed tool statistics")
      expect(stats.tools.usage).toMatchObject([
        { name: "read", calls: 1, succeeded: 1, failed: 0, durationP50: 250 },
        { name: "edit", calls: 1, succeeded: 0, failed: 1, durationP50: 2_000 },
        { name: "pending", calls: 1, succeeded: 0, failed: 0, unfinished: 1 },
      ])

      const summary = yield* SessionStats.get({
        from: Date.UTC(2026, 0, 1),
        to: Date.UTC(2026, 1, 1),
        timezone: "UTC",
      })
      expect(summary.models.map((model) => String(model.model.id))).toEqual(["large", "sonnet", "fork-new"])
      expect(summary.tools).toEqual({
        mode: "summary",
        totals: { calls: 3, succeeded: 1, failed: 1, unfinished: 1 },
      })

      const withoutTools = yield* SessionStats.get({
        from: Date.UTC(2026, 0, 1),
        to: Date.UTC(2026, 1, 1),
        timezone: "UTC",
        tools: "none",
      })
      expect(withoutTools.tools).toEqual({ mode: "none" })
      expect(
        (yield* SessionStats.get({
          from: Date.UTC(2026, 0, 6),
          to: Date.UTC(2026, 0, 7),
          tools: "none",
          series: "daily",
        })).series,
      ).toEqual([])

      const project = yield* SessionStats.get({ projectID, timezone: "UTC", tools: "none" })
      expect(DateTime.toEpochMillis(project.range.from)).toBe(Date.UTC(2025, 11, 30, 10))

      const error = yield* Effect.flip(
        SessionStats.get({ from: Date.UTC(2026, 1, 1), to: Date.UTC(2026, 0, 1), tools: "none" }),
      )
      expect(error).toEqual(
        new SessionStats.InvalidRangeError({ from: Date.UTC(2026, 1, 1), to: Date.UTC(2026, 0, 1) }),
      )

      const future = yield* Effect.flip(SessionStats.get({ from: Number.MAX_SAFE_INTEGER, tools: "none" }))
      expect(future._tag).toBe("SessionStats.InvalidRangeError")

      yield* db
        .insert(IntelligenceEvaluationTable)
        .values(
          [
            {
              id: "priced",
              session_id: sessionID,
              cost: 0.75,
              input_tokens: 11,
              output_tokens: 7,
              time_created: Date.UTC(2026, 0, 2, 0, 30),
            },
            {
              id: "unknown",
              session_id: childID,
              cost: null,
              input_tokens: 3,
              output_tokens: 2,
              time_created: Date.UTC(2026, 0, 2, 0, 30),
            },
            {
              id: "other-project",
              session_id: otherSessionID,
              cost: 99,
              input_tokens: 99,
              output_tokens: 99,
              time_created: Date.UTC(2026, 0, 2, 0, 30),
            },
            {
              id: "at-end",
              session_id: sessionID,
              cost: 99,
              input_tokens: 99,
              output_tokens: 99,
              time_created: Date.UTC(2026, 0, 2, 1),
            },
          ].map((row) => ({
            ...row,
            operation: "response_quality",
            evaluation_kind: "gate",
            fingerprint: row.id,
            policy: "test",
            decision: "accepted",
            model: "evaluator",
            issues: [],
            duration: 1,
            source_hash: "source",
            candidate_hash: "candidate",
          })),
        )
        .run()
        .pipe(Effect.orDie)
      const daily = yield* SessionStats.get({
        projectID,
        from: Date.UTC(2026, 0, 2),
        to: Date.UTC(2026, 0, 2, 1),
        timezone: "America/Los_Angeles",
        tools: "none",
        series: "daily",
      })
      expect(daily.cost).toBe(Money.USD.make(0.75))
      expect(daily.tokens.input).toBe(14)
      expect(daily.costCoverage).toEqual({ reported: 0, estimated: 0, unknown: 1, legacy: 1 })
      expect(daily.series).toEqual([
        {
          date: "2026-01-01",
          sessions: 0,
          steps: 0,
          tokens: { input: 14, output: 9, reasoning: 0, cache: { read: 0, write: 0 } },
          cost: Money.USD.make(0.75),
          costCoverage: daily.costCoverage,
          models: [],
        },
      ])
    }),
  )
})

function assistant(
  id: string,
  created: number,
  content: SessionMessage.AssistantContent[],
  model = "sonnet",
  scale = 1,
) {
  return SessionMessage.Assistant.make({
    id: SessionMessage.ID.make(id),
    type: "assistant",
    agent: Agent.ID.make("build"),
    model: { id: Model.ID.make(model), providerID: Provider.ID.make("anthropic") },
    content,
    cost: Money.USD.make(1.5 * scale),
    tokens: { input: 10 * scale, output: 5 * scale, reasoning: 2 * scale, cache: { read: 4 * scale, write: scale } },
    time: { created: DateTime.makeUnsafe(created), completed: DateTime.makeUnsafe(created + 2_000) },
  })
}

function messageRow(
  sessionID: Session.ID,
  seq: number,
  message: SessionMessage.Info,
): typeof SessionMessageTable.$inferInsert {
  const encoded = encodeMessage(message)
  const { id, type, ...data } = encoded
  return { id: SessionMessage.ID.make(id), session_id: sessionID, type, seq, time_created: encoded.time.created, data }
}
