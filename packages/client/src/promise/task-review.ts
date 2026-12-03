import { delegationAnswer } from "@opencode/schema/delegation-answer"
import type { make } from "./generated/client.js"
import type { TodoContribution, TodoExternalReport, TodoReconciliation } from "./generated/types.js"

export type AnswerRef = { sessionID: string; messageID: string; requestID?: string; archive?: boolean }
export type ReviewRow = {
  group: "current" | "previous" | "differences" | "verification"
  id: string
  name: string
  state?:
    | TodoExternalReport["status"]
    | TodoContribution["execution"]
    | "cancelled"
    | "passed"
    | "accepted"
    | "unverified"
  details: string[]
  attempt?: { driver?: string; request: string; child?: string }
  proof?: { reference: string; exit?: number; output?: string; explanation?: string }
  answer?: AnswerRef
}

/** Both clients use the same task revision and exact evidence identities. */
export function taskReview(report: TodoReconciliation): ReviewRow[] {
  const rows: ReviewRow[] = []
  const external = report.external
  function delivery(attempt: TodoExternalReport, group: "current" | "previous") {
    rows.push({
      group,
      id: "external/" + attempt.requestID,
      name: [attempt.driver, attempt.requestID].filter(Boolean).join(" · "),
      attempt: { driver: attempt.driver, request: attempt.requestID, child: attempt.childID },
      state: attempt.cancelledAt != null ? "cancelled" : attempt.status,
      details: [attempt.childID, attempt.excerpt].filter((s): s is string => !!s),
      answer:
        attempt.messageID && attempt.childID
          ? {
              sessionID: report.sessionID,
              messageID: attempt.messageID,
              requestID: attempt.requestID,
              archive: external?.responseArchive,
            }
          : undefined,
    })
  }
  external?.reports.forEach((attempt) => delivery(attempt, "current"))
  external?.previousReports?.forEach((attempt) => delivery(attempt, "previous"))
  function native(child: TodoContribution, index: number, attempts: TodoContribution[]) {
    const replaced = child.execution === "interrupted" && index < attempts.length - 1
    rows.push({
      group: child.current && !replaced ? "current" : "previous",
      id: child.sessionID + "/" + child.promptID,
      name: child.sessionID,
      attempt: { request: child.promptID, child: child.sessionID },
      state: child.completion?.status === "cancelled" ? "cancelled" : child.execution,
      details: [child.response?.text].filter((s): s is string => !!s),
      answer: child.response && { sessionID: child.sessionID, messageID: child.response.messageID },
    })
  }
  report.ownContributions?.forEach(native)
  for (const input of report.inputs) input.contributions.forEach(native)
  for (const difference of report.disagreements ?? []) {
    rows.push({
      group: "differences",
      id: "finding/" + difference.subject,
      name: difference.subject,
      details: difference.observations.map((fact) => fact.requestID + " → " + fact.value),
    })
  }
  for (const difference of report.conflictingChecks ?? []) {
    rows.push({
      group: "differences",
      id: "checks/" + difference.outcomes.map((outcome) => outcome.callID).join("/"),
      name: difference.outcomes.map((outcome) => outcome.taskID).join(" / "),
      details: difference.outcomes.map(
        (outcome) => (outcome.passed ? "✓ " : "× ") + outcome.sessionID + " · " + outcome.callID,
      ),
    })
  }
  const evidence = report.task.evidence
  for (const check of [external?.previousFailure, external?.check]) {
    if (!check) continue
    const cited =
      report.acceptance === "accepted" &&
      check.passed &&
      evidence?.callID === check.callID &&
      evidence.messageID === check.messageID
    rows.push({
      group: "verification",
      id: "check/" + check.messageID + "/" + check.callID,
      name: report.task.externalInputs?.command ?? check.callID,
      proof: {
        reference: check.callID + " · " + check.messageID,
        exit: check.exit ?? undefined,
        output: check.excerpt,
        explanation: cited ? evidence?.explanation : undefined,
      },
      state: cited
        ? "accepted"
        : check.passed
          ? "passed"
          : check.exit != null && check.exit !== 0
            ? "failed"
            : "unverified",
      details: [
        check.callID + " · " + check.messageID,
        check.exit != null ? "exit " + check.exit : undefined,
        check.excerpt,
        cited ? evidence?.explanation : undefined,
      ].filter((s): s is string => !!s),
    })
  }
  if (!external && evidence && report.acceptance === "accepted") {
    rows.push({
      group: "verification",
      id: "evidence/" + evidence.callID,
      name: report.acceptedCommand ?? evidence.tool,
      proof: { reference: evidence.callID + " · " + evidence.messageID, explanation: evidence.explanation },
      state: "accepted",
      details: [evidence.callID + " · " + evidence.messageID, evidence.explanation],
    })
  }
  return rows
}

export type AnswerPage = { text: string; next?: string; source: "archive" | "delivery" | "child" }

type Client = ReturnType<typeof make>
type ResponseClient = {
  session: { message: Pick<Client["session"]["message"], "get"> }
  harness: Pick<Client["harness"], "delegationResponse">
}

export async function readTaskAnswer(
  client: ResponseClient,
  ref: AnswerRef,
  signal: AbortSignal,
  cursor?: string,
): Promise<AnswerPage> {
  if (ref.requestID && ref.archive) {
    try {
      const page = await client.harness.delegationResponse(
        { sessionID: ref.sessionID, requestID: ref.requestID, cursor },
        { signal },
      )
      if (page && (page.text || page.next || cursor)) return { ...page, source: "archive" }
      if (cursor) throw new Error("The recorded response is no longer available")
    } catch (error) {
      // Session readers without host administration can still inspect their delivered receipt.
      if (cursor || signal.aborted || !(error instanceof Error) || error.name !== "ConsoleForbiddenError") throw error
    }
  }
  const message = await client.session.message.get({ sessionID: ref.sessionID, messageID: ref.messageID }, { signal })
  if (message.id !== ref.messageID) throw new Error("Unexpected response message")
  if (ref.requestID) {
    const value = delegationAnswer(ref.requestID, message)
    if (!value) throw new Error("Invalid delivery for " + ref.requestID)
    return { text: [value.text, value.error].filter(Boolean).join("\n"), source: "delivery" }
  }
  if (message.type !== "assistant") throw new Error("Expected a child assistant response")
  return {
    text: message.content.flatMap((part) => (part.type === "text" ? [part.text] : [])).join("\n"),
    source: "child",
  }
}
