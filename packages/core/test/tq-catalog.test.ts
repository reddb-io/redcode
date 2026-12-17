import { expect } from "bun:test"
import { ToolFailure } from "@opencode/ai"
import { Agent } from "@opencode/core/agent"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Image } from "@opencode/core/image"
import { Location } from "@opencode/core/location"
import { Session } from "@opencode/core/session"
import { Tool } from "@opencode/core/tool"
import type { SessionTodo } from "@opencode/schema/session-todo"
import { create, name, createSessionTasks, sessionName, type Catalog } from "@opencode/core/tool/plugin/tq-catalog"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Effect } from "effect"
import { tempLocationLayer } from "./fixture/location"
import { testEffect } from "./lib/effect"
import { imagePassthrough } from "./lib/image"
import { executeTool, registerToolPlugin, toolDefinitions, toolIdentity } from "./lib/tool"
import { host } from "./plugin/host"

const it = testEffect(
  AppNodeBuilder.build(LayerNode.group([Tool.node]), [
    Location.node.replace(tempLocationLayer),
    Image.node.replace(imagePassthrough),
  ]),
)
const sessionID = Session.ID.make("ses_tq_tasks")
const call = (operation: string, value = "", agent = "build") => ({
  ...toolIdentity,
  agent: Agent.ID.make(agent),
  sessionID,
  call: { type: "tool-call" as const, id: "call_tq", name, input: { operation, value } },
})
const tasks = [
  { id: "007", phase: "build" as const, status: "blocked", priority: "high", content: "private build task" },
  { id: "008", phase: "design" as const, status: "pending", priority: "low", content: "private design task" },
]

function fixture(options: { deny?: boolean; legacy?: boolean; rejected?: boolean } = {}) {
  const queries: Parameters<Catalog["execute"]>[0][] = []
  const reads: Session.ID[] = []
  const permission = host().permission
  const checks: Parameters<typeof permission.assert>[0][] = []
  const plugin = create(
    () => ({
      execute: async (request) => {
        queries.push(request)
        return { ok: !options.rejected, hit: false, invalidated: 0, checks: 2, value: 1 }
      },
    }),
    (session) =>
      Effect.sync(() => {
        reads.push(session)
        return options.legacy ? [{ status: "completed", priority: "medium", content: "old" }] : tasks
      }),
  )
  const registration = registerToolPlugin(plugin, {
    permission: {
      ...permission,
      assert: (input) => {
        checks.push(input)
        return options.deny ? Effect.fail(new ToolFailure({ message: "declined" })) : Effect.void
      },
    },
  })
  return { queries, checks, reads, registration }
}

it.effect("a location releases the catalog once when its task plugin scope closes", () =>
  Effect.gen(function* () {
    const closed: string[] = []
    const plugin = createSessionTasks(
      (location) => ({
        execute: async () => ({ ok: true, hit: false, checks: 2, invalidated: 0, value: 0 }),
        close: async () => {
          closed.push(location.directory)
        },
      }),
      () => Effect.succeed([]),
    )
    yield* Effect.scoped(
      Effect.gen(function* () {
        yield* registerToolPlugin(plugin)
        expect(closed).toHaveLength(0)
      }),
    )
    expect(closed).toHaveLength(1)
  }),
)

it.effect("opt-in task tool binds the current session and phase, preserving only ID, priority and status", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    expect((yield* toolDefinitions(registry)).some((d) => d.name === name)).toBe(false)
    const test = fixture()
    yield* test.registration
    expect((yield* toolDefinitions(registry)).some((d) => d.name === name)).toBe(true)
    const res = yield* executeTool(registry, call("count_status", "blocked"))
    expect(res.status).toBe("completed")
    expect(res.output).toBe('{"answer":1}')
    expect(test.checks[0]).toMatchObject({
      action: "todowrite",
      sessionID,
      agent: "build",
      source: { type: "tool", messageID: toolIdentity.messageID, id: "call_tq" },
    })
    expect(test.reads).toEqual([sessionID])
    expect(test.queries[0]).toEqual({
      scope: "build",
      question: "Count session tasks with status blocked",
      format: "json",
      wire: '{"tasks":[{"id":"007","status":"blocked","priority":"high"}]}',
    })
    const list = yield* executeTool(registry, call("list", "", "plan"))
    expect(list.output).toBe('{"tasks":[{"id":"008","status":"pending","priority":"low"}]}')
    expect(test.queries).toHaveLength(1)
  }),
)

it.effect("permission failure cannot read or query the task list", () =>
  Effect.gen(function* () {
    const test = fixture({ deny: true })
    const registry = yield* Tool.Service
    yield* test.registration
    const response = yield* executeTool(registry, call("count"))
    expect(response.status).toBe("error")
    expect(test.reads).toHaveLength(0)
    expect(test.queries).toHaveLength(0)
  }),
)

it.effect("invalid bindings fail and a hidden task is indistinguishable from an absent one", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const test = fixture()
    yield* test.registration
    for (const input of [
      call("status", "007 | ."),
      call("count_priority", "pending"),
      call("count", "x"),
      call("delete"),
    ]) {
      expect((yield* executeTool(registry, input)).status).toBe("error")
    }
    expect(test.reads).toHaveLength(0)
    const missing = yield* executeTool(registry, call("status", "008"))
    expect(missing.output).toBe('{"answer":null}')
    expect(test.queries).toHaveLength(0)
  }),
)

it.effect("legacy rows without IDs use a minimal list without invoking tq", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const test = fixture({ legacy: true })
    yield* test.registration
    const response = yield* executeTool(registry, call("count"))
    expect(response.output).toBe('{"tasks":[{"id":null,"status":"completed","priority":"medium"}]}')
    expect(test.queries).toHaveLength(0)
  }),
)

it.effect("a rejected catalog result does not return a guessed answer or dump the list", () =>
  Effect.gen(function* () {
    const test = fixture({ rejected: true })
    const registry = yield* Tool.Service
    yield* test.registration
    expect((yield* executeTool(registry, call("priority", "007"))).status).toBe("error")
    expect(test.queries[0].question).toBe("Get session task priority for 007")
  }),
)

const runSelection = (input: unknown) => ({
  ...toolIdentity,
  sessionID,
  call: { type: "tool-call" as const, id: "call_session", name: sessionName, input },
})
function unified(
  options: { rows?: readonly SessionTodo.Info[]; value?: unknown; deny?: boolean; reject?: boolean } = {},
) {
  const queries: Parameters<Catalog["execute"]>[0][] = []
  const reads: Session.ID[] = []
  const plugin = createSessionTasks(
    () => ({
      execute: async (request) => {
        queries.push(request)
        return {
          ok: !options.reject,
          value: options.value,
          hit: queries.length > 1,
          invalidated: 0,
          checks: queries.length === 1 ? 2 : 0,
        }
      },
    }),
    (id) =>
      Effect.sync(() => {
        reads.push(id)
        return options.rows ?? tasks
      }),
  )
  const registration = registerToolPlugin(plugin, {
    permission: {
      ...host().permission,
      assert: () => (options.deny ? Effect.fail(new ToolFailure({ message: "declined" })) : Effect.void),
    },
  })
  return { registration, queries, reads }
}

it.effect("a single optional reader provides the old minimal list and combines typed filters", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ value: ["007"] })
    yield* fixture.registration
    const list = yield* executeTool(registry, runSelection({}))
    expect(list.output).toBe('{"tasks":[{"id":"007","status":"blocked","priority":"high"}]}')
    expect(fixture.queries).toHaveLength(0)
    const ids = yield* executeTool(registry, runSelection({ status: "blocked", priority: "high", view: "ids" }))
    expect(ids.output).toBe('{"ids":["007"]}')
    expect(fixture.queries[0]).toEqual({
      scope: "build",
      format: "json",
      question: "List session task IDs with status blocked and priority high",
      wire: list.output,
    })
    const rows = yield* executeTool(registry, runSelection({ status: "blocked", priority: "high" }))
    expect(rows.output).toEqual(list.output)
    expect(rows.metadata).toMatchObject({ route: "catalog", hit: true, checks: 0 })
    expect(fixture.reads).toHaveLength(3)
  }),
)

it.effect("counts bind both conditions without fetching the list first", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ value: 0 })
    yield* fixture.registration
    expect(
      (yield* executeTool(registry, runSelection({ status: "pending", priority: "high", view: "count" }))).output,
    ).toBe('{"count":0}')
    expect(fixture.queries[0].question).toBe("Count session tasks with status pending and priority high")
  }),
)

it.effect("an ID lookup preserves leading zeros and applies additional restrictions", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ value: ["007"] })
    yield* fixture.registration
    expect((yield* executeTool(registry, runSelection({ id: "007", priority: "low" }))).output).toBe('{"tasks":[]}')
    expect((yield* executeTool(registry, runSelection({ id: "007", view: "count" }))).output).toBe('{"count":1}')
    expect(fixture.queries[0].question).toBe("List session task IDs matching 007")
  }),
)

it.effect("unsupported arguments fail before accessing the session", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified()
    yield* fixture.registration
    for (const input of [
      { status: "open" },
      { priority: "urgent" },
      { view: "summary" },
      { id: "" },
      { id: "foo | ." },
      { id: "a".repeat(129) },
      { operation: "list", value: "status:pending" },
      { filter: ".tasks" },
      { sessionID: "other" },
    ]) {
      expect((yield* executeTool(registry, runSelection(input))).status).toBe("error")
    }
    expect(fixture.reads).toHaveLength(0)
  }),
)

it.effect("denied requests cannot read or query the board", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ deny: true })
    yield* fixture.registration
    expect((yield* executeTool(registry, runSelection({}))).status).toBe("error")
    expect(fixture.reads).toHaveLength(0)
    expect(fixture.queries).toHaveLength(0)
  }),
)

it.effect("legacy rows respect selection including missing IDs", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ rows: [...tasks, { content: "Old", priority: "low", status: "pending" }] })
    yield* fixture.registration
    expect((yield* executeTool(registry, runSelection({ status: "pending", view: "ids" }))).output).toBe(
      '{"ids":[null]}',
    )
    expect((yield* executeTool(registry, runSelection({ priority: "high", view: "count" }))).output).toBe('{"count":1}')
    expect(fixture.queries).toHaveLength(0)
  }),
)

it.effect("empty boards have deterministic filtered responses", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ rows: [] })
    yield* fixture.registration
    expect((yield* executeTool(registry, runSelection({ view: "count" }))).output).toBe('{"count":0}')
    expect((yield* executeTool(registry, runSelection({ view: "ids" }))).output).toBe('{"ids":[]}')
    expect(fixture.queries).toHaveLength(0)
  }),
)

it.effect("fail closed on invalid or out-of-phase catalog results", () =>
  Effect.gen(function* () {
    const registry = yield* Tool.Service
    const fixture = unified({ value: ["008"] })
    yield* fixture.registration
    expect((yield* executeTool(registry, runSelection({ view: "ids" }))).status).toBe("error")
    expect((yield* executeTool(registry, runSelection({ view: "count" }))).status).toBe("error")
  }),
)
