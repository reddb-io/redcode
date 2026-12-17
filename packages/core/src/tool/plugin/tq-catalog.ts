import { ToolFailure } from "@opencode/ai"
import type { Context, Plugin } from "@opencode/plugin/effect/plugin"
import type { Session } from "@opencode/schema/session"
import { SessionTodo } from "@opencode/schema/session-todo"
import type { Tool } from "@opencode/schema/tool"
import { Effect, Schema } from "effect"
import { SdkPlugins } from "../../plugin/sdk.js"
import { SessionTodoStore } from "../../session/todo-store.js"

export const name = "tq_tasks"

export const Input = Schema.Struct({
  operation: Schema.Literals([
    "count",
    "count_status",
    "count_priority",
    "ids_status",
    "ids_priority",
    "status",
    "priority",
    "list",
  ]),
  value: Schema.String.check(Schema.isMaxLength(128)),
})

export interface Catalog {
  readonly close?: () => Promise<void>
  readonly execute: (input: {
    scope: string
    question: string
    format: "json"
    wire: string
  }) => Promise<{ ok: boolean; value?: unknown; hit: boolean; invalidated: number; checks: number }>
}

type Read = (session: Session.ID) => Effect.Effect<ReadonlyArray<SessionTodo.Info>>
type Open = (location: Context["location"]) => Catalog

const openCatalog = (open: Open, location: Context["location"]) =>
  Effect.acquireRelease(
    Effect.sync(() => open(location)),
    (catalog) => Effect.promise(() => catalog.close?.() ?? Promise.resolve()),
  )

function question(input: typeof Input.Type) {
  const value = input.value
  switch (input.operation) {
    case "count":
      return value === "" ? "Count session tasks" : undefined
    case "count_status":
    case "ids_status":
      if (!Schema.is(SessionTodo.Status)(value)) return
      return input.operation === "count_status"
        ? "Count session tasks with status " + value
        : "List session task IDs with status " + value
    case "count_priority":
    case "ids_priority":
      if (!Schema.is(SessionTodo.Priority)(value)) return
      return input.operation === "count_priority"
        ? "Count session tasks with priority " + value
        : "List session task IDs with priority " + value
    case "status":
    case "priority":
      if (!/^[a-zA-Z0-9_-]+$/.test(value)) return
      return "Get session task " + input.operation + " for " + value
    case "list":
      return value === "" ? "list" : undefined
  }
}

function result(data: unknown, metadata: Record<string, unknown>) {
  const output = JSON.stringify(data)
  return { output, content: output, metadata }
}

export const sessionName = "session_tasks"
export const SessionInput = Schema.Struct({
  status: Schema.optionalKey(SessionTodo.Status),
  priority: Schema.optionalKey(SessionTodo.Priority),
  id: Schema.optionalKey(Schema.String.check(Schema.isPattern(/^[a-zA-Z0-9_-]{1,128}$/))),
  view: Schema.optionalKey(Schema.Literals(["rows", "ids", "count"])),
})

type Selection = typeof SessionInput.Type
type Row = Pick<SessionTodo.Info, "priority" | "status"> & { id: string | null }

const visible = Effect.fn("SessionTasks.visible")(function* (ctx: Context, context: Tool.Context, read: Read) {
  yield* ctx.permission.assert({
    action: "todowrite",
    resources: ["*"],
    save: ["*"],
    sessionID: context.sessionID,
    agent: context.agent,
    source: { type: "tool", messageID: context.messageID, id: context.id },
  })
  const all = yield* read(context.sessionID)
  const tasks = SessionTodo.forAgent(all, context.agent).map((task) => ({
    id: task.id ?? null,
    status: task.status,
    priority: task.priority,
  }))
  return tasks
})

const runQuery = Effect.fn("SessionTasks.query")(function* (
  catalog: Catalog,
  context: Tool.Context,
  tasks: Row[],
  query: string,
) {
  const response = yield* Effect.tryPromise({
    try: () =>
      catalog.execute({
        scope: SessionTodo.phase(context.agent),
        question: query,
        format: "json",
        wire: JSON.stringify({ tasks }),
      }),
    catch: (error) => new ToolFailure({ message: "Task catalog execution failed", error }),
  })
  if (!response.ok) return yield* new ToolFailure({ message: "No validated result for the current task schema" })
  return response
})

function plan(input: Selection) {
  if (input.id) return "List session task IDs matching " + input.id
  const prefix = input.view === "count" ? "Count session tasks" : "List session task IDs"
  if (input.status && input.priority) return prefix + " with status " + input.status + " and priority " + input.priority
  if (input.status) return prefix + " with status " + input.status
  if (input.priority) return prefix + " with priority " + input.priority
  if (input.view === "count") return prefix
  if (input.view === "ids") return "List all session task IDs"
}

function matches(row: Row, input: Selection) {
  return (
    (!input.id || row.id === input.id) &&
    (!input.status || row.status === input.status) &&
    (!input.priority || row.priority === input.priority)
  )
}

function project(tasks: Row[], view: Selection["view"]) {
  if (view === "count") return { count: tasks.length }
  if (view === "ids") return { ids: tasks.map((t) => t.id) }
  return { tasks }
}

const select = Effect.fn("SessionTasks.select")(function* (
  catalog: Catalog,
  context: Tool.Context,
  tasks: Row[],
  input: Selection,
) {
  const query = plan(input)
  if (!query) return result({ tasks }, { route: "list", hit: false })
  if (tasks.length === 0) return result(project([], input.view), { route: "empty", hit: false })
  const ids = new Set(tasks.map((t) => t.id))
  if (ids.has(null) || ids.size !== tasks.length)
    return result(
      project(
        tasks.filter((t) => matches(t, input)),
        input.view,
      ),
      { route: "legacy", hit: false },
    )

  const { value, hit, checks, invalidated } = yield* runQuery(catalog, context, tasks, query)
  const metadata = { route: "catalog", hit, checks, invalidated }
  if (!input.id && input.view === "count") {
    if (typeof value !== "number" || !Number.isSafeInteger(value) || value < 0 || value > tasks.length)
      return yield* new ToolFailure({ message: "Invalid task count" })
    return result({ count: value }, metadata)
  }
  if (!Array.isArray(value) || value.some((id) => typeof id !== "string" || !ids.has(id)))
    return yield* new ToolFailure({ message: "Invalid task IDs" })
  const selected = new Set(value)
  const rows = tasks.filter((t) => selected.has(t.id))
  if (
    rows.length !== value.length ||
    rows.some((row, i) => row.id !== value[i] || (input.id ? row.id !== input.id : !matches(row, input)))
  )
    return yield* new ToolFailure({ message: "Invalid task selection" })
  // When looking up one ID, apply any extra predicates to the matching row.
  return result(project(input.id ? rows.filter((row) => matches(row, input)) : rows, input.view), metadata)
})

/** Register a single session reader. Empty input preserves the ordinary list response. */
export function createSessionTasks(open: Open, read: Read): Plugin {
  return {
    id: "redcode.tool.session-tasks",
    effect: Effect.fn("SessionTasks.Plugin")(function* (ctx: Context) {
      const catalog = yield* openCatalog(open, ctx.location)
      yield* ctx.tool
        .transform((editor) =>
          editor.add({
            name: sessionName,
            options: { codemode: false, permission: "todowrite" },
            description:
              'Read current session tasks. Filter by status, priority or id, combined with AND. Use view "count" for totals, "ids" for ordered IDs, or "rows" for IDs, statuses and priorities. Pass {} for all rows.',
            input: SessionInput,
            output: Schema.String,
            execute: (input, context) =>
              visible(ctx, context, read).pipe(Effect.flatMap((tasks) => select(catalog, context, tasks, input))),
          }),
        )
        .pipe(Effect.orDie)
    }),
  }
}

/** Original D14 protocol, kept for existing embedders and paired replays. */
export function create(open: Open, read: Read): Plugin {
  return {
    id: "redcode.tool.tq-tasks",
    effect: Effect.fn("TqTasks.Plugin")(function* (ctx: Context) {
      const catalog = yield* openCatalog(open, ctx.location)
      yield* ctx.tool
        .transform((editor) =>
          editor.add({
            name,
            options: { codemode: false, permission: "todowrite" },
            description:
              "Read current session task IDs, statuses and priorities. Choose count for the total, count_status or ids_status with a status value (pending, in_progress, blocked, completed, cancelled), count_priority or ids_priority with a priority (high, medium, low), status or priority with a task ID. Use list for combinations or other calculations. For count or list set value to the empty string. Results are an answer or a list of task rows.",
            input: Input,
            output: Schema.String,
            execute: (input, context) =>
              Effect.gen(function* () {
                const query = question(input)
                if (!query) return yield* new ToolFailure({ message: "Invalid task query or value" })
                const tasks = yield* visible(ctx, context, read)
                if (query === "list" || tasks.length === 0 || tasks.some((task) => task.id === null))
                  return result({ tasks }, { route: query === "list" ? "list" : "legacy", hit: false })
                if (
                  (input.operation === "status" || input.operation === "priority") &&
                  !tasks.some((task) => task.id === input.value)
                )
                  return result({ answer: null }, { route: "missing", hit: false })
                const response = yield* runQuery(catalog, context, tasks, query)
                return result(
                  { answer: response.value },
                  {
                    route: "catalog",
                    hit: response.hit,
                    invalidated: response.invalidated,
                    checks: response.checks,
                  },
                )
              }),
          }),
        )
        .pipe(Effect.orDie)
    }),
  }
}

/** Opt-in installation for an embedded host. Bind the live store once, before location activation. */
export const install = Effect.fn("TqTasks.install")(function* (open: Open) {
  const plugins = yield* SdkPlugins.Service
  const todos = yield* SessionTodoStore.Service
  yield* plugins.register(createSessionTasks(open, todos.get))
})
