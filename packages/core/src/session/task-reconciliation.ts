export * as SessionTaskReconciliation from "./task-reconciliation.js"

import { SessionTodo } from "@opencode/schema/session-todo"
import { differingFindings, reportedFindings, type ReportedFindings } from "@opencode/schema/delegation-answer"
import { SubagentReview } from "@opencode/schema/subagent-review"
import { makeGlobalNode } from "@opencode/util/effect/app-node"
import { Context, Effect, Layer } from "effect"
import { Job } from "../job.js"
import { SubagentCompletion } from "./subagent-completion.js"
import { SessionMessage } from "./message.js"
import { SessionSchema } from "./schema.js"
import { SessionStore } from "./store.js"
import { SessionTaskAssignments } from "./task-assignments.js"
import { SessionTaskFacts } from "./task-facts.js"
import { SessionTaskGraph } from "./task-graph.js"
import { SessionTaskExternal } from "./task-external.js"
import { SessionTaskIntegration } from "./task-integration.js"
import { SessionTodoEvidence } from "./todo-evidence.js"
import { SessionTodoStore } from "./todo-store.js"

export const LIMITS = { response: SubagentCompletion.REPORT_LIMIT, checks: 8, paths: 128 }

type CheckOutcome = { passed: boolean; callID: string; sessionID: string }

function commandKey(location: SessionSchema.Info["location"], check: SessionTaskFacts.Result) {
  if (check.exit === undefined || (check.tool !== "shell" && check.tool !== "bash")) return
  const args = check.input
  if (typeof args !== "object" || args === null || !("command" in args) || typeof args.command !== "string") return
  return SessionTaskFacts.hash([location, check.tool, "workdir" in args ? args.workdir : null, args.command])
}

const make = Effect.gen(function* () {
  const todos = yield* SessionTodoStore.Service
  const assignments = yield* SessionTaskAssignments.Service
  const facts = yield* SessionTaskFacts.Service
  const store = yield* SessionStore.Service
  const jobs = yield* Job.Service

  const inspect = Effect.fn("SessionTaskReconciliation.inspect")(function* (
    sessionID: SessionSchema.ID,
    taskID: string,
    revision?: number,
  ) {
    const tasks = yield* todos.get(sessionID)
    const task = tasks.find((task) => task.id === taskID)
    if (!task) return yield* new SessionTodo.Error({ message: `Unknown task ${taskID} in this session` })
    if (revision !== undefined && task.revision !== revision)
      return yield* new SessionTodo.Error({
        message: `Task ${taskID} changed; its current revision is ${task.revision}`,
      })
    const snapshot = yield* assignments.inspect(sessionID, tasks)
    const delegated = snapshot.assignments
    const observed = yield* facts.load(sessionID)
    // Compare only the latest visible exit for each command in each current child.
    // Command text can contain private input; only opaque call references leave this map.
    const observations = new Map<string, Map<string, CheckOutcome>>()
    const answers: ReportedFindings[] = []
    const invalid = SessionTaskGraph.invalidated(
      tasks,
      tasks
        .filter((task) => {
          if (task.status !== "completed") return false
          if (
            SessionTaskGraph.stale(tasks, task) ||
            SessionTaskExternal.completionError(task, observed) ||
            SessionTaskAssignments.completionError(delegated, task, observed.results) ||
            SessionTaskIntegration.completionError(task, tasks, delegated, observed.results)
          )
            return true
          if (!task.evidence) return true
          const proof = observed.results.find(
            (entry) => entry.callID === task.evidence?.callID && entry.messageID === task.evidence.messageID,
          )
          return (
            !proof?.successful ||
            proof.hash !== task.evidence.hash ||
            SessionTodoEvidence.invalidating(observed.results, proof) !== undefined
          )
        })
        .flatMap((task) => (task.id ? [task.id] : [])),
    )
    const inspectedIDs = [...(task.dependencies ?? [])]
    if (delegated.some((entry) => entry.taskID === taskID)) inspectedIDs.push(taskID)
    const inspected = yield* Effect.forEach(inspectedIDs, (id) =>
      Effect.gen(function* () {
        const input = tasks.find((task) => task.id === id)
        if (!input) return yield* new SessionTodo.Error({ message: `Missing prerequisite ${id} for task ${taskID}` })
        const related = delegated.filter((entry) => entry.taskID === id).toSorted((a, b) => a.assigned - b.assigned)
        const contributions = yield* Effect.forEach(related, (assignment) =>
          Effect.gen(function* () {
            const child = yield* store.get(assignment.sessionID)
            const brief = SubagentReview.read(child?.metadata)
            if (brief?.task?.promptID !== assignment.promptID)
              return yield* new SessionTodo.Error({
                message: `Delegation ${assignment.sessionID} changed while collecting results; inspect it again`,
              })
            const completion = brief.completion?.promptID === assignment.promptID ? brief.completion : undefined
            const job = yield* jobs.get(assignment.sessionID)
            const messages = yield* store.messages({
              sessionID: assignment.sessionID,
              order: "asc",
              cursor: { id: SessionMessage.ID.make(assignment.promptID), direction: "next" },
            })
            // Later user turns in the same child thread are not answers to this assignment.
            const nextTurn = messages.findIndex((message) => message.type === "user" && message.id !== assignment.promptID)
            const turn = nextTurn < 0 ? messages : messages.slice(0, nextTurn)
            const response = turn.findLast(
              (message) =>
                message.type === "assistant" &&
                message.time.completed !== undefined &&
                message.content.some((part) => part.type === "text" && part.text.length > 0),
            )
            const text = response ? SubagentCompletion.text(response) : undefined
            if (text && assignment.current && assignment.state === "settled" &&
              (completion?.status === "completed" || (!completion && assignment.outcome === "succeeded")))
              answers.push(reportedFindings(assignment.sessionID, text))
            const childFacts = yield* facts.load(assignment.sessionID, { descendants: true })
            const messageIDs = new Set(messages.map((message) => message.id))
            const results = childFacts.results.filter((entry) =>
              entry.sessionID === assignment.sessionID
                ? messageIDs.has(SessionMessage.ID.make(entry.messageID))
                : entry.completed >= assignment.assigned,
            )
            const checks = results.filter((entry) => entry.kind === "verification")
            const edits = results.filter(
              (entry) => entry.kind === "edit" && !entry.abandoned && (entry.successful || !entry.settled),
            )
            const paths = [...new Set(edits.flatMap((entry) => entry.paths))].toSorted()
            return {
              sessionID: assignment.sessionID,
              taskRevision: assignment.revision,
              promptID: assignment.promptID,
              fingerprint: assignment.fingerprint,
              current: assignment.current,
              context: assignment.context,
              execution:
                assignment.state === "running"
                  ? ("running" as const)
                  : completion?.status === "error" ||
                      (!completion && (job?.status === "error" || assignment.outcome === "failed"))
                    ? ("failed" as const)
                    : completion?.status === "cancelled" ||
                        (!completion && (job?.status === "cancelled" || assignment.outcome === "interrupted"))
                      ? ("interrupted" as const)
                      : completion?.status === "completed" ||
                          job?.status === "completed" ||
                          assignment.outcome === "succeeded"
                        ? ("succeeded" as const)
                        : ("unknown" as const),
              ...(brief?.result ? { review: brief.result } : {}),
              ...(completion ? { completion } : {}),
              ...(response && text !== undefined
                ? {
                    response: {
                      messageID: response.id,
                      text: SubagentCompletion.parentReport(assignment.sessionID, { text, messageID: response.id }),
                      hash: SessionTaskFacts.hash(text),
                      bytes: Buffer.byteLength(text),
                      truncated: text.length > LIMITS.response,
                    },
                  }
                : {}),
              checks: checks.slice(-LIMITS.checks).map((entry) => {
                const invalidated = SessionTodoEvidence.invalidating(childFacts.results, entry)
                if (
                  child &&
                  assignment === related.at(-1) &&
                  assignment.current &&
                  !invalidated &&
                  entry.settled &&
                  !entry.abandoned &&
                  entry.sessionID === assignment.sessionID
                ) {
                  const key = commandKey(child.location, entry)
                  if (key) {
                    const group = observations.get(key) ?? new Map<string, CheckOutcome>()
                    group.set(id, { passed: entry.exit === 0, callID: entry.callID, sessionID: child.id })
                    observations.set(key, group)
                  }
                }
                return {
                  callID: entry.callID,
                  messageID: entry.messageID,
                  tool: entry.tool,
                  hash: entry.hash,
                  completed: entry.completed,
                  successful: entry.successful,
                  settled: entry.settled,
                  fresh: entry.successful && entry.settled && !invalidated,
                  ...(invalidated
                    ? {
                        invalidatedBy: {
                          sessionID: invalidated.sessionID,
                          messageID: invalidated.messageID,
                          callID: invalidated.callID,
                        },
                      }
                    : {}),
                }
              }),
              omittedChecks: Math.max(0, checks.length - LIMITS.checks),
              changedPaths: paths.slice(0, LIMITS.paths),
              omittedPaths: Math.max(0, paths.length - LIMITS.paths),
              unknownWriteScope:
                edits.some((entry) => entry.paths.length === 0) ||
                results.some(
                  (entry) =>
                    (entry.tool === "shell" || entry.tool === "bash") && !SessionTaskFacts.readOnly(entry.input),
                ),
            } satisfies SessionTodo.Contribution
          }),
        )
        const acceptance = acceptanceOf(input, invalid)
        const latest = contributions.at(-1)
        return {
          task: input,
          acceptance,
          contributions,
          issues: [
            ...(acceptance === "accepted"
              ? []
              : [`Prerequisite ${id} is ${acceptance}; parent acceptance is required`]),
            ...(related.some((entry) => entry.state === "running") ? ["Delegated work is still running"] : []),
            ...(latest && !latest.current
              ? ["The latest delegation uses an older task contract or shared objective"]
              : []),
            ...(latest && latest.execution !== "succeeded" ? [`Latest execution outcome: ${latest.execution}`] : []),
            ...(latest && latest.review?.decision !== "verified"
              ? [`Result review: ${latest.review?.decision ?? "unverified"}`]
              : []),
            ...(contributions.some((entry) => entry.unknownWriteScope || entry.omittedPaths > 0)
              ? ["Changed-file coverage is incomplete; inspect source sessions before integrating"]
              : []),
          ],
        } satisfies SessionTodo.ReconciliationInput
      }),
    )
    const inputs = inspected.filter((input) => input.task.id !== taskID)
    const ownContributions = inspected.find((input) => input.task.id === taskID)?.contributions
    const conflictingChecks = []
    const issuesByTask = new Map(inputs.map((input) => [input.task.id, input.issues]))
    for (const group of observations.values()) {
      if (group.size < 2) continue
      const outcomes = [...group.values()]
      const passed = outcomes.find((check) => check.passed)
      const failed = outcomes.find((check) => !check.passed)
      if (!passed || !failed) continue
      conflictingChecks.push({ outcomes: [...group].map(([taskID, check]) => ({ taskID, ...check })) })
      for (const id of group.keys()) {
        issuesByTask
          .get(id)
          ?.push(
            `The same command passed in ${passed.callID} and failed in ${failed.callID}. Verify it on the integration checkout before drawing a conclusion.`,
          )
      }
    }
    const paths = [
      ...new Set(inputs.flatMap((input) => input.contributions.flatMap((entry) => entry.changedPaths))),
    ].toSorted()
    const overlaps = paths.flatMap((path) => {
      const taskIDs = inputs
        .filter((input) => input.contributions.some((entry) => entry.changedPaths.includes(path)))
        .flatMap((input) => (input.task.id ? [input.task.id] : []))
      return taskIDs.length > 1 ? [{ path, taskIDs }] : []
    })
    const previous = task.externalInputs && task.revision
      ? yield* todos.previousExternalRequests(sessionID, taskID, task.revision)
      : []
    const external = SessionTaskExternal.inspect(task, observed, previous, answers)
    const disagreements = differingFindings(answers)
    const integrationIssues = SessionTaskIntegration.issues(task, tasks, delegated)
    const executionSettled = !external?.reports.some((report) => report.status === "pending") && inputs.every((input) =>
      input.contributions.length
        ? input.contributions.every((entry) => entry.execution !== "running")
        : input.acceptance === "accepted",
    )
    const accepted = inputs
      .filter(
        (input) =>
          input.acceptance === "accepted" && input.contributions.every((entry) => entry.execution !== "running"),
      )
      .map((input) => input.task.id!)
    const acceptance = acceptanceOf(task, invalid)
    const evidence = task.evidence
    const proof = acceptance === "accepted" && evidence
      ? observed.results.find((entry) =>
          entry.sessionID === sessionID && entry.callID === evidence.callID && entry.messageID === evidence.messageID)
      : undefined
    const args = proof?.tool === "shell" || proof?.tool === "bash" ? proof.input : undefined
    const acceptedCommand = args && typeof args === "object" && "command" in args && typeof args.command === "string"
      ? args.command
      : undefined
    return {
      sessionID,
      task,
      acceptance,
      ...(acceptedCommand ? { acceptedCommand } : {}),
      ...(ownContributions ? { ownContributions } : {}),
      ...(disagreements.length ? { disagreements } : {}),
      ...(conflictingChecks.length ? { conflictingChecks } : {}),
      fingerprint: SessionTaskGraph.fingerprint(task, tasks),
      observedAt: Date.now(),
      executionSettled,
      ...(external ? { external } : {}),
      acceptanceReady: !external?.issue && inputs.every((input) => input.acceptance === "accepted"),
      convergence: {
        required: task.dependencies ?? [],
        accepted,
        waitingFor: (task.dependencies ?? []).filter((id) => !accepted.includes(id)),
        ready: executionSettled && !external?.issue && accepted.length === inputs.length,
      },
      context: snapshot.context,
      inputs,
      ...(task.integration
        ? {
            integration: {
              binding: task.integration,
              contractCurrent: integrationIssues.length === 0,
              issues: integrationIssues,
            },
          }
        : {}),
      overlaps,
    } satisfies SessionTodo.Reconciliation
  })
  return { inspect }
})

export class Service extends Context.Service<Service, Effect.Success<typeof make>>()(
  "@redcode/SessionTaskReconciliation",
) {}
export const node = makeGlobalNode({
  service: Service,
  layer: Layer.effect(Service, make),
  deps: [SessionTodoStore.node, SessionTaskAssignments.node, SessionTaskFacts.node, SessionStore.node, Job.node],
})

function acceptanceOf(task: SessionTodo.Info, invalid: ReadonlySet<string>) {
  if (task.status === "completed") {
    if (!task.evidence) return "unverified" as const
    return task.id && invalid.has(task.id) ? ("stale" as const) : ("accepted" as const)
  }
  if (task.status === "cancelled") return "cancelled" as const
  if (task.status === "blocked") return "blocked" as const
  return "pending" as const
}
