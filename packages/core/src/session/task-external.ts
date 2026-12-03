export * as SessionTaskExternal from "./task-external.js"

import type { SessionTodo } from "@opencode/schema/session-todo"
import { delegationAnswer, reportedFindings, type ReportedFindings } from "@opencode/schema/delegation-answer"
import { DateTime, Option, Schema } from "effect"
import { createHash } from "node:crypto"
import path from "node:path"
import { stripVTControlCharacters } from "node:util"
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

function report(
  requestID: string,
  message?: Delivery,
  answers?: ReportedFindings[],
): SessionTodo.ExternalReport {
  if (!message) return { requestID, status: "pending" }
  const value = delegationAnswer(requestID, message)
  if (!value) return { requestID, messageID: message.id, status: "empty" }
  const text = value.text
  if (value.status === "completed" && text) answers?.push(reportedFindings(requestID, text))
  const excerpt = (text || value.error || "").slice(-1200)
  return {
    requestID,
    messageID: message.id,
    driver: value.driver,
    childID: value.childID,
    ...(value.cancelledAt !== undefined ? { cancelledAt: value.cancelledAt } : {}),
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

function parentCheck(result: SessionTaskFacts.Result, passed: boolean) {
  const output = Option.getOrUndefined(checkOutput(result.summary))?.output?.at(-1)?.text
  const excerpt = output && stripVTControlCharacters(output).slice(-1200)
  return {
    callID: result.callID,
    messageID: result.messageID,
    passed,
    exit: result.exit,
    ...(excerpt ? { excerpt } : {}),
  }
}

export function inspect(
  task: SessionTodo.Info,
  observed: Observed,
  previous?: readonly string[],
  answers?: ReportedFindings[],
): SessionTodo.Reconciliation["external"] {
  if (!task.externalInputs) return
  const { requestIDs, command } = task.externalInputs
  const reports = requestIDs.map((id) => report(id, observed.deliveries.get(id), answers))
  const review =
    previous
      ? {
          previousReports: previous
            .filter((id) => !requestIDs.includes(id))
            .map((id) => report(id, observed.deliveries.get(id))),
        }
      : undefined
  const missing = reports.find((item) => item.status !== "completed")
  if (missing)
    return {
      reports,
      ...review,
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
  const ordered = attempts.toSorted((a, b) => b.started! - a.started! || b.completed - a.completed)
  const latest = ordered[0]
  if (!latest)
    return {
      reports,
      ...review,
      issue: "Run the declared integration command in the parent checkout after all external deliveries",
    }
  const passed =
    latest.settled &&
    latest.successful &&
    !latest.abandoned &&
    latest.exit === 0 &&
    !SessionTodoEvidence.invalidating(observed.results, latest)
  const check = parentCheck(latest, passed)
  const failure =
    previous &&
    ordered.find(
      (entry) => entry !== latest && entry.settled && !entry.abandoned && entry.exit !== undefined && entry.exit !== 0,
    )
  return {
    reports,
    ...review,
    ...(failure ? { previousFailure: parentCheck(failure, false) } : {}),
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
