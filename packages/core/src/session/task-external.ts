export * as SessionTaskExternal from "./task-external.js"

import type { SessionTodo } from "@opencode/schema/session-todo"
import { delegationSnapshot } from "@opencode/util/delegation-activity"
import { DateTime, Option, Schema } from "effect"
import { createHash } from "node:crypto"
import path from "node:path"
import type { SessionMessage } from "./message.js"
import { SessionTodoEvidence } from "./todo-evidence.js"
import type { SessionTaskFacts } from "./task-facts.js"

type Delivery = SessionMessage.Synthetic
type Observed = {
  sessionID: string
  directory?: string | null
  results: ReadonlyArray<SessionTaskFacts.Result>
  deliveries: ReadonlyMap<string, Delivery>
}

// Index references only. Most sessions never reconcile an external delivery.
export function receipts(messages: ReadonlyArray<SessionMessage.Info>) {
  const deliveries = new Map<string, Delivery>()
  for (const message of messages) {
    if (message.type !== "synthetic" || message.metadata?.source !== "external-delegation") continue
    const id = message.metadata.taskID
    if (typeof id === "string" && message.id === `msg_external_${createHash("sha256").update(id).digest("hex")}`)
      deliveries.set(id, message)
  }
  return deliveries
}

const decode = Schema.decodeUnknownOption(
  Schema.fromJsonString(
    Schema.Struct({
      driver: Schema.Literals(["codex", "claude"]),
      taskID: Schema.String,
      childID: Schema.String,
      status: Schema.Literals(["completed", "failed", "interrupted"]),
      events: Schema.optionalKey(Schema.Array(Schema.Struct({ kind: Schema.String, text: Schema.String }))),
      error: Schema.optionalKey(Schema.NullOr(Schema.String)),
    }),
  ),
)

function report(requestID: string, message?: Delivery): SessionTodo.ExternalReport {
  if (!message) return { requestID, status: "pending" }
  const body = /^<delegated_task_result>\s*([\s\S]*)\s*<\/delegated_task_result>$/.exec(message.text)?.[1]
  const value = body && Option.getOrUndefined(decode(body))
  const meta = delegationSnapshot(message.metadata?.delegation)
  if (
    !value ||
    value.taskID !== requestID ||
    (meta &&
      (meta.childID !== value.childID ||
        meta.driver !== value.driver ||
        meta.taskID !== requestID ||
        meta.status !== value.status))
  )
    return { requestID, messageID: message.id, status: "empty" }
  const text = value.events
    ?.filter((event) => event.kind === "text")
    .map((event) => event.text)
    .join("")
    .trim()
  const excerpt = (text || value.error || "").slice(-1200)
  return {
    requestID,
    messageID: message.id,
    driver: value.driver,
    childID: value.childID,
    status: value.status === "completed" && !text ? "empty" : value.status,
    ...(excerpt ? { excerpt } : {}),
  }
}

const checkOutput = Schema.decodeUnknownOption(
  Schema.fromJsonString(
    Schema.Struct({
      output: Schema.optionalKey(Schema.Array(Schema.Struct({ text: Schema.String }))),
    }),
  ),
)

export function inspect(task: SessionTodo.Info, observed: Observed): SessionTodo.Reconciliation["external"] {
  if (!task.externalInputs) return
  const { requestIDs, command } = task.externalInputs
  const reports = requestIDs.map((id) => report(id, observed.deliveries.get(id)))
  const missing = reports.find((item) => item.status !== "completed")
  if (missing)
    return {
      reports,
      issue: `External delivery ${missing.requestID} is ${missing.status}; inspect its source before accepting this task`,
    }
  const after = Math.max(...requestIDs.map((id) => DateTime.toEpochMillis(observed.deliveries.get(id)!.time.created)))
  const attempts = observed.results.filter((entry) => {
    if (entry.sessionID !== observed.sessionID || (entry.tool !== "shell" && entry.tool !== "bash")) return false
    const args = entry.input
    if (!args || typeof args !== "object" || !("command" in args) || args.command !== command) return false
    if ("background" in args && args.background) return false
    if (
      "workdir" in args &&
      args.workdir !== undefined &&
      (!observed.directory ||
        typeof args.workdir !== "string" ||
        path.resolve(observed.directory, args.workdir) !== path.resolve(observed.directory))
    )
      return false
    return entry.started !== undefined && entry.started > after
  })
  const latest = attempts.toSorted((a, b) => b.started! - a.started! || b.completed - a.completed)[0]
  if (!latest)
    return {
      reports,
      issue: "Run the declared integration command in the parent checkout after all external deliveries",
    }
  const passed =
    latest.settled &&
    latest.successful &&
    !latest.abandoned &&
    latest.exit === 0 &&
    !SessionTodoEvidence.invalidating(observed.results, latest)
  const excerpt = Option.getOrUndefined(checkOutput(latest.summary))?.output?.at(-1)?.text.slice(-1200)
  const check = { callID: latest.callID, messageID: latest.messageID, passed, ...(excerpt ? { excerpt } : {}) }
  return {
    reports,
    check,
    ...(!passed
      ? { issue: `Parent integration check ${check.callID} has not passed; compare both reports with this check` }
      : {}),
  }
}

export function completionError(task: SessionTodo.Info, observed: Observed) {
  const external = inspect(task, observed)
  if (!external) return
  if (external.issue) return external.issue
  if (external.check?.callID !== task.evidence?.callID || external.check?.messageID !== task.evidence?.messageID)
    return `Task ${task.id} must cite its successful parent integration check ${external.check?.callID}`
}
