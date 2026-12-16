export * as SessionStats from "./stats.js"

import { DateTime, Effect, Option, Schema } from "effect"
import { and, desc, eq, getTableColumns, gte, inArray, lt, sql } from "drizzle-orm"
import { Model } from "@opencode/schema/model"
import { Money } from "@opencode/schema/money"
import { Project } from "@opencode/schema/project"
import { Provider } from "@opencode/schema/provider"
import { Event } from "@opencode/schema/event"
import { SessionEvent } from "@opencode/schema/session-event"
import { ToolMode } from "@opencode/schema/session-stats"
import { TokenUsage } from "@opencode/schema/token-usage"
import { Database } from "../database/database.js"
import { EventTable } from "../event/sql.js"
import { IntelligenceEvaluationTable } from "../intelligence/sql.js"
import { SessionMessageTable, SessionTable } from "./sql.js"
import type { Session } from "@opencode/schema/session"
import { worktreeScope } from "./worktree-scope.js"
import { fromRow } from "./info.js"

/** Drill into the same assistant steps counted by the dashboard. The cursor is a session ID, so
 * several matching turns (or a later change of the session's configured model) cannot duplicate a row. */
export const modelSessions = Effect.fn("SessionStats.modelSessions")(function* (input: {
  from: number
  to: number
  project?: Project.ID
  scopeDirectory?: string
  worktree?: string
  providerID: string
  modelID: string
  variant?: string
  before?: Session.ID
}) {
  const db = (yield* Database.Service).db
  const tree = yield* worktreeScope(db, input.project, input.worktree)
  const pageSize = 50
  const rows = yield* db.select(getTableColumns(SessionTable)).from(SessionMessageTable)
    .innerJoin(SessionTable, eq(SessionTable.id, SessionMessageTable.session_id))
    .where(and(
      eq(SessionMessageTable.type, "assistant"),
      gte(SessionMessageTable.time_created, input.from),
      lt(SessionMessageTable.time_created, input.to),
      sql`(${SessionTable.fork_session_id} IS NULL OR ${SessionMessageTable.time_created} >= ${SessionTable.time_created})`,
      sql`json_extract(${SessionMessageTable.data}, '$.model.providerID') = ${input.providerID}`,
      sql`json_extract(${SessionMessageTable.data}, '$.model.id') = ${input.modelID}`,
      sql`nullif(json_extract(${SessionMessageTable.data}, '$.model.variant'), '') IS ${input.variant ?? null}`,
      input.project ? eq(SessionTable.project_id, input.project) : undefined,
      input.scopeDirectory ? eq(SessionTable.directory, input.scopeDirectory) : undefined,
      tree,
      input.before ? lt(SessionTable.id, input.before) : undefined,
    ))
    .groupBy(SessionTable.id).orderBy(desc(SessionTable.id)).limit(pageSize + 1).pipe(Effect.orDie)
  const data = rows.slice(0, pageSize).map(row => fromRow(row))
  return { data, next: rows.length > pageSize ? data.at(-1)!.id : undefined }
})

type Input = {
  readonly from?: number
  readonly to?: number
  readonly projectID?: Project.ID
  readonly worktree?: string
  readonly scopeDirectory?: string
  readonly timezone?: string
  readonly series?: "daily"
  readonly tools?: ToolMode
}

type Tokens = {
  input: number
  output: number
  reasoning: number
  cache: { read: number; write: number }
}

type MessageRow = {
  sessionID: string
  parentID: string | null
  type: "user" | "assistant"
  timeCreated: number
  providerID: string | null
  modelID: string | null
  variant: string | null
  input: number | null
  output: number | null
  reasoning: number | null
  cacheRead: number | null
  cacheWrite: number | null
  cost: number | null
  costStatus: string | null
}

type ToolRow = {
  name: string | null
  status: string | null
  duration: number | null
}

type ToolSummaryRow = {
  calls: number
  succeeded: number
  failed: number
  unfinished: number
}

type ModelAggregate = {
  model: Model.Ref
  steps: number
  tokens: Tokens
  cost: number
  costCoverage: ReturnType<typeof emptyCoverage>
}

type ToolAggregate = {
  name: string
  calls: number
  succeeded: number
  failed: number
  unfinished: number
  durations: number[]
}

const decodeUsage = Schema.decodeUnknownOption(SessionEvent.UsageRecorded.data)
const Window = 31 * 24 * 60 * 60 * 1_000

export class InvalidRangeError extends Schema.TaggedError<InvalidRangeError>()("SessionStats.InvalidRangeError", {
  from: Schema.Finite,
  to: Schema.Finite,
}) {}

export const get = Effect.fn("SessionStats.get")(function* (input: Input = {}) {
  const db = (yield* Database.Service).db
  const to = input.to ?? Date.now()
  if (input.from !== undefined && input.from >= to) return yield* new InvalidRangeError({ from: input.from, to })
  const tree = yield* worktreeScope(db, input.projectID, input.worktree)
  const sessionsInScope = and(
    input.projectID === undefined ? undefined : eq(SessionTable.project_id, input.projectID),
    input.scopeDirectory === undefined ? undefined : eq(SessionTable.directory, input.scopeDirectory),
    tree,
  )
  const project = sessionsInScope ? sql`AND ${sessionsInScope}` : sql``
  const from =
    input.from ??
    (yield* db
      .get<{ time: number | null }>(
        sql`
        SELECT min(message.time_created) AS time
        FROM ${SessionMessageTable} AS message
        JOIN ${SessionTable} ON ${SessionTable.id} = message.session_id
        WHERE message.type IN ('user', 'assistant')
          AND message.time_created < ${to}
          AND (${SessionTable.fork_session_id} IS NULL OR message.time_created >= ${SessionTable.time_created})
          ${project}
      `,
      )
      .pipe(Effect.orDie))?.time ??
    to
  const ranges = windows(from, to)
  const toolMode = input.tools ?? "summary"
  const sessions = new Set<string>()
  const subagents = new Set<string>()
  const activity = new Map<string, number>()
  const models = new Map<string, ModelAggregate>()
  const tools = new Map<string, ToolAggregate>()
  const totals = {
    prompts: 0,
    steps: 0,
    tokens: emptyTokens(),
    cost: 0,
    costCoverage: emptyCoverage(),
  }
  const toolTotals = { calls: 0, succeeded: 0, failed: 0, unfinished: 0 }
  const dateKey = makeDateKey(input.timezone)
  const daily = new Map<
    string,
    {
      date: string
      sessions: Set<string>
      steps: number
      tokens: Tokens
      cost: number
      costCoverage: ReturnType<typeof emptyCoverage>
      models: Map<string, ModelAggregate>
    }
  >()
  const bucket = (time: number) => {
    if (!input.series) return
    const date = dateKey(time)
    const current = daily.get(date) ?? {
      date,
      sessions: new Set<string>(),
      steps: 0,
      tokens: emptyTokens(),
      cost: 0,
      costCoverage: emptyCoverage(),
      models: new Map<string, ModelAggregate>(),
    }
    daily.set(date, current)
    return current
  }

  yield* Effect.forEach(
    ranges,
    (range) =>
      db
        .all<MessageRow>(
          sql`
          SELECT
            message.session_id AS sessionID,
            ${SessionTable.parent_id} AS parentID,
            message.type AS type,
            message.time_created AS timeCreated,
            json_extract(message.data, '$.model.providerID') AS providerID,
            json_extract(message.data, '$.model.id') AS modelID,
            json_extract(message.data, '$.model.variant') AS variant,
            json_extract(message.data, '$.tokens.input') AS input,
            json_extract(message.data, '$.tokens.output') AS output,
            json_extract(message.data, '$.tokens.reasoning') AS reasoning,
            json_extract(message.data, '$.tokens.cache.read') AS cacheRead,
            json_extract(message.data, '$.tokens.cache.write') AS cacheWrite,
            json_extract(message.data, '$.cost') AS cost,
            json_extract(message.data, '$.costAssessment.status') AS costStatus
          FROM ${SessionMessageTable} AS message
          JOIN ${SessionTable} ON ${SessionTable.id} = message.session_id
          WHERE message.type IN ('user', 'assistant')
            AND message.time_created >= ${range.from}
            AND message.time_created < ${range.to}
            AND (${SessionTable.fork_session_id} IS NULL OR message.time_created >= ${SessionTable.time_created})
            ${project}
        `,
        )
        .pipe(
          Effect.orDie,
          Effect.tap((rows) =>
            Effect.sync(() => {
              rows.forEach((row) => {
                const point = bucket(row.timeCreated)
                if (row.parentID === null) {
                  sessions.add(row.sessionID)
                  point?.sessions.add(row.sessionID)
                } else subagents.add(row.sessionID)
                if (row.type === "user") {
                  if (row.parentID === null) totals.prompts++
                  return
                }

                totals.steps++
                const tokens = rowTokens(row)
                addTokens(totals.tokens, tokens)
                totals.cost += row.cost ?? 0
                const accounted =
                  row.cost !== null ||
                  Object.values(tokens.cache).reduce((a, b) => a + b, tokens.input + tokens.output + tokens.reasoning) >
                    0
                if (accounted) cover(totals.costCoverage, row.costStatus)
                if (point) {
                  point.steps++
                  addTokens(point.tokens, tokens)
                  point.cost += row.cost ?? 0
                  if (accounted) cover(point.costCoverage, row.costStatus)
                }
                const day = dateKey(row.timeCreated)
                activity.set(day, (activity.get(day) ?? 0) + 1)
                if (!row.providerID || !row.modelID) return
                const key = `${row.providerID}/${row.modelID}#${row.variant ?? ""}`
                const model = models.get(key) ?? {
                  model: {
                    providerID: Provider.ID.make(row.providerID),
                    id: Model.ID.make(row.modelID),
                    variant: row.variant ? Model.VariantID.make(row.variant) : undefined,
                  },
                  steps: 0,
                  tokens: emptyTokens(),
                  cost: 0,
                  costCoverage: emptyCoverage(),
                }
                models.set(key, model)
                model.steps++
                model.cost += row.cost ?? 0
                if (accounted) cover(model.costCoverage, row.costStatus)
                addTokens(model.tokens, tokens)
                if (point) {
                  const group = point.models.get(key) ?? {
                    model: model.model,
                    steps: 0,
                    tokens: emptyTokens(),
                    cost: 0,
                    costCoverage: emptyCoverage(),
                  }
                  point.models.set(key, group)
                  group.steps++
                  addTokens(group.tokens, tokens)
                  group.cost += row.cost ?? 0
                  if (accounted) cover(group.costCoverage, row.costStatus)
                }
              })
            }),
          ),
        ),
    { concurrency: 1, discard: true },
  )

  if (toolMode !== "none")
    yield* Effect.forEach(
      ranges,
      (range) => {
        if (toolMode === "summary")
          return db
            .get<ToolSummaryRow>(
              sql`
            WITH calls AS MATERIALIZED (
              SELECT json_extract(content.value, '$.state.status') AS status
              FROM ${SessionMessageTable} AS message
              JOIN ${SessionTable} ON ${SessionTable.id} = message.session_id,
                json_each(message.data, '$.content') AS content
              WHERE message.type = 'assistant'
                AND message.time_created >= ${range.from}
                AND message.time_created < ${range.to}
                AND (${SessionTable.fork_session_id} IS NULL OR message.time_created >= ${SessionTable.time_created})
                AND json_extract(content.value, '$.type') = 'tool'
                ${project}
            )
            SELECT
              count(*) AS calls,
              count(*) FILTER (WHERE status = 'completed') AS succeeded,
              count(*) FILTER (WHERE status = 'error') AS failed,
              count(*) FILTER (WHERE status IS NULL OR status NOT IN ('completed', 'error')) AS unfinished
            FROM calls
          `,
            )
            .pipe(
              Effect.orDie,
              Effect.tap((row) =>
                Effect.sync(() => {
                  if (!row) return
                  toolTotals.calls += row.calls
                  toolTotals.succeeded += row.succeeded
                  toolTotals.failed += row.failed
                  toolTotals.unfinished += row.unfinished
                }),
              ),
              Effect.asVoid,
            )
        return db
          .all<ToolRow>(
            sql`
          SELECT
            json_extract(content.value, '$.name') AS name,
            json_extract(content.value, '$.state.status') AS status,
            CASE
              WHEN json_extract(content.value, '$.time.completed') IS NULL THEN NULL
              ELSE json_extract(content.value, '$.time.completed')
                - coalesce(json_extract(content.value, '$.time.ran'), json_extract(content.value, '$.time.created'))
            END AS duration
          FROM ${SessionMessageTable} AS message
          JOIN ${SessionTable} ON ${SessionTable.id} = message.session_id,
            json_each(message.data, '$.content') AS content
          WHERE message.type = 'assistant'
            AND message.time_created >= ${range.from}
            AND message.time_created < ${range.to}
            AND (${SessionTable.fork_session_id} IS NULL OR message.time_created >= ${SessionTable.time_created})
            AND json_extract(content.value, '$.type') = 'tool'
            ${project}
        `,
          )
          .pipe(
            Effect.orDie,
            Effect.tap((rows) =>
              Effect.sync(() => {
                rows.forEach((row) => {
                  addToolStatus(toolTotals, row.status)
                  if (!row.name) return
                  const tool = tools.get(row.name) ?? {
                    name: row.name,
                    calls: 0,
                    succeeded: 0,
                    failed: 0,
                    unfinished: 0,
                    durations: [],
                  }
                  tools.set(row.name, tool)
                  addToolStatus(tool, row.status)
                  if (row.duration !== null) tool.durations.push(row.duration)
                })
              }),
            ),
            Effect.asVoid,
          )
      },
      { concurrency: 1, discard: true },
    )

  const ids = yield* db
    .select({ id: SessionTable.id })
    .from(SessionTable)
    .where(sessionsInScope)
    .all()
    .pipe(Effect.orDie)
  const events = (yield* Effect.forEach(
    batches(ids.map((row) => row.id)),
    (batch) =>
      db
        .select({ data: EventTable.data, time: EventTable.created })
        .from(EventTable)
        .where(
          and(
            inArray(EventTable.aggregate_id, batch),
            eq(
              EventTable.type,
              Event.versionedType(SessionEvent.UsageRecorded.type, SessionEvent.UsageRecorded.durable.version),
            ),
            gte(EventTable.created, from),
            lt(EventTable.created, to),
          ),
        )
        .all()
        .pipe(Effect.orDie),
    { concurrency: 4 },
  )).flat()
  events.forEach((row) => {
    const decoded = decodeUsage(row.data)
    if (Option.isNone(decoded)) return
    addTokens(totals.tokens, decoded.value.tokens)
    totals.cost += decoded.value.cost
    cover(totals.costCoverage, decoded.value.costAssessment?.status)
    const point = bucket(row.time)
    if (point) {
      addTokens(point.tokens, decoded.value.tokens)
      point.cost += decoded.value.cost
      cover(point.costCoverage, decoded.value.costAssessment?.status)
    }
  })

  // Evaluator charges are separate from model-message and auxiliary usage-event accounting.
  const evaluations = yield* db
    .select({
      time: IntelligenceEvaluationTable.time_created,
      input: IntelligenceEvaluationTable.input_tokens,
      output: IntelligenceEvaluationTable.output_tokens,
      cost: IntelligenceEvaluationTable.cost,
      unpriced: IntelligenceEvaluationTable.unpriced_cost,
    })
    .from(IntelligenceEvaluationTable)
    .leftJoin(SessionTable, eq(SessionTable.id, IntelligenceEvaluationTable.session_id))
    .where(
      and(
        gte(IntelligenceEvaluationTable.time_created, from),
        lt(IntelligenceEvaluationTable.time_created, to),
        sessionsInScope,
      ),
    )
    .all()
    .pipe(Effect.orDie)
  evaluations.forEach((row) => {
    const tokens = { input: row.input, output: row.output, reasoning: 0, cache: { read: 0, write: 0 } }
    const status = row.unpriced || (row.cost === null && row.input + row.output > 0) ? "unknown" : undefined
    addTokens(totals.tokens, tokens)
    totals.cost += row.cost ?? 0
    cover(totals.costCoverage, status)
    const point = bucket(row.time)
    if (!point) return
    addTokens(point.tokens, tokens)
    point.cost += row.cost ?? 0
    cover(point.costCoverage, status)
  })

  if (input.series && daily.size) {
    // Advance calendar labels in UTC so DST cannot duplicate or omit a local date.
    const first = Date.parse(dateKey(from))
    const count = Math.round((Date.parse(dateKey(to - 1)) - first) / 86_400_000) + 1
    Array.from({ length: count }, (_, index) =>
      new Date(first + index * 86_400_000).toISOString().slice(0, 10),
    ).forEach((date) => {
      if (!daily.has(date))
        daily.set(date, {
          date,
          sessions: new Set<string>(),
          steps: 0,
          tokens: emptyTokens(),
          cost: 0,
          costCoverage: emptyCoverage(),
          models: new Map(),
        })
    })
  }

  const days = [...activity.entries()].sort(([a], [b]) => a.localeCompare(b))
  return {
    range: {
      from: DateTime.makeUnsafe(from),
      to: DateTime.makeUnsafe(to),
      ...(input.worktree ? { worktree: input.worktree } : {}),
      ...(input.scopeDirectory ? { scopeDirectory: input.scopeDirectory } : {}),
    },
    sessions: sessions.size,
    subagents: subagents.size,
    prompts: totals.prompts,
    steps: totals.steps,
    tokens: totals.tokens,
    cost: Money.USD.make(totals.cost),
    costCoverage: totals.costCoverage,
    tools:
      toolMode === "none"
        ? { mode: toolMode }
        : toolMode === "summary"
          ? { mode: toolMode, totals: toolTotals }
          : {
              mode: toolMode,
              totals: toolTotals,
              usage: [...tools.values()]
                .sort((a, b) => b.calls - a.calls)
                .map((tool) => ({
                  name: tool.name,
                  calls: tool.calls,
                  succeeded: tool.succeeded,
                  failed: tool.failed,
                  unfinished: tool.unfinished,
                  durationP50: median(tool.durations),
                })),
            },
    activeDays: days.length,
    streak: longestStreak(days.map(([date]) => date)),
    activity: days.map(([date, steps]) => ({ date, steps })),
    ...(input.series
      ? {
          series: [...daily.values()]
            .sort((a, b) => a.date.localeCompare(b.date))
            .map((point) => ({
              date: point.date,
              sessions: point.sessions.size,
              steps: point.steps,
              tokens: point.tokens,
              cost: Money.USD.make(point.cost),
              costCoverage: point.costCoverage,
              models: [...point.models.values()].map((model) => ({ ...model, cost: Money.USD.make(model.cost) })),
            })),
        }
      : {}),
    models: [...models.values()]
      .sort((a, b) => TokenUsage.total(b.tokens) - TokenUsage.total(a.tokens))
      .map((model) => ({ ...model, cost: Money.USD.make(model.cost) })),
  }
})

function windows(from: number, to: number) {
  return Array.from({ length: Math.ceil((to - from) / Window) }, (_, index) => ({
    from: from + index * Window,
    to: Math.min(to, from + (index + 1) * Window),
  }))
}

function batches(ids: string[]) {
  return Array.from({ length: Math.ceil(ids.length / 500) }, (_, index) => ids.slice(index * 500, (index + 1) * 500))
}

function rowTokens(row: MessageRow): Tokens {
  return {
    input: row.input ?? 0,
    output: row.output ?? 0,
    reasoning: row.reasoning ?? 0,
    cache: { read: row.cacheRead ?? 0, write: row.cacheWrite ?? 0 },
  }
}

function emptyTokens(): Tokens {
  return { input: 0, output: 0, reasoning: 0, cache: { read: 0, write: 0 } }
}

function addTokens(target: Tokens, source: Tokens) {
  target.input += source.input
  target.output += source.output
  target.reasoning += source.reasoning
  target.cache.read += source.cache.read
  target.cache.write += source.cache.write
}

function addToolStatus(
  target: { calls: number; succeeded: number; failed: number; unfinished: number },
  status: string | null,
) {
  target.calls++
  if (status === "completed") {
    target.succeeded++
    return
  }
  if (status === "error") {
    target.failed++
    return
  }
  target.unfinished++
}

function makeDateKey(timezone = "UTC") {
  const formatter = new Intl.DateTimeFormat("en-US", {
    timeZone: timezone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  })
  return (time: number) => {
    const parts = Object.fromEntries(formatter.formatToParts(time).map((part) => [part.type, part.value]))
    return `${parts.year}-${parts.month}-${parts.day}`
  }
}

function longestStreak(days: string[]) {
  return days.reduce(
    (result, day, index) => {
      const previous = days[index - 1]
      const current = previous && dayOrdinal(day) - dayOrdinal(previous) === 1 ? result.current + 1 : 1
      return { current, longest: Math.max(result.longest, current) }
    },
    { current: 0, longest: 0 },
  ).longest
}

function dayOrdinal(value: string) {
  const [year, month, day] = value.split("-").map(Number)
  return Math.floor(Date.UTC(year, month - 1, day) / 86_400_000)
}

function median(values: number[]) {
  if (values.length === 0) return undefined
  const sorted = values.toSorted((a, b) => a - b)
  const middle = Math.floor(sorted.length / 2)
  return sorted.length % 2 === 0 ? (sorted[middle - 1] + sorted[middle]) / 2 : sorted[middle]
}

function emptyCoverage() {
  return { reported: 0, estimated: 0, unknown: 0, legacy: 0 }
}
function cover(coverage: ReturnType<typeof emptyCoverage>, status: string | null | undefined) {
  if (status === "reported" || status === "estimated" || status === "unknown") {
    coverage[status]++
    return
  }
  coverage.legacy++
}
