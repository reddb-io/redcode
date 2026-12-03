import { Option, Schema } from "effect"

const snapshot = Schema.Struct({
  driver: Schema.Literals(["codex", "claude"]),
  taskID: Schema.String,
  childID: Schema.String,
  status: Schema.Literals(["completed", "failed", "interrupted"]),
})
const decodeSnapshot = Schema.decodeUnknownOption(snapshot)
const decodeAnswer = Schema.decodeUnknownOption(
  Schema.fromJsonString(
    Schema.Struct({
      ...snapshot.fields,
      events: Schema.optionalKey(Schema.Array(Schema.Struct({ kind: Schema.String, text: Schema.String }))),
      error: Schema.optionalKey(Schema.NullOr(Schema.String)),
      cancelledAt: Schema.optionalKey(Schema.Finite),
    }),
  ),
)

/** Read only the terminal receipt delivered for this request. Harness IDs are not session IDs. */
export function delegationAnswer(
  requestID: string,
  message: { type: string; text?: string; metadata?: Record<string, unknown> },
) {
  if (
    message.type !== "synthetic" ||
    message.metadata?.source !== "external-delegation" ||
    message.metadata.taskID !== requestID ||
    !message.text
  )
    return
  const body = /^<delegated_task_result>\s*([\s\S]*?)\s*<\/delegated_task_result>$/.exec(message.text)?.[1]
  if (!body) return
  const payload = Option.getOrUndefined(decodeAnswer(body))
  if (!payload || payload.taskID !== requestID) return
  if (message.metadata.delegation !== undefined) {
    const meta = Option.getOrUndefined(decodeSnapshot(message.metadata.delegation))
    if (
      !meta ||
      meta.taskID !== requestID ||
      meta.childID !== payload.childID ||
      meta.driver !== payload.driver ||
      meta.status !== payload.status
    )
      return
  }
  const text = (payload.events ?? [])
    .filter((event) => event.kind === "text")
    .map((event) => event.text)
    .join("")
    .trim()
  return {
    driver: payload.driver,
    childID: payload.childID,
    status: payload.status,
    text,
    error: payload.error,
    cancelledAt: payload.status === "interrupted" ? payload.cancelledAt : undefined,
  }
}

export function reportedFindings(requestID: string, text: string) {
  const facts = new Map<string, string>()
  for (const match of text.matchAll(/^[ \t]*Finding\[([^\]\r\n]{1,120})\][ \t]*=[ \t]*(.{1,480})\r?$/gim)) {
    const subject = match[1]!.trim()
    const value = match[2]!.trim()
    if (subject && value) facts.set(subject, value)
    if (facts.size === 32) break
  }
  return { requestID, facts }
}

export type ReportedFindings = ReturnType<typeof reportedFindings>

/** Compare explicitly named observations. Unstructured prose remains available for human review. */
export function differingFindings(answers: Iterable<ReportedFindings>) {
  const groups = new Map<string, Map<string, string>>()
  for (const answer of answers) {
    for (const [subject, value] of answer.facts) {
      const group = groups.get(subject) ?? new Map<string, string>()
      group.set(answer.requestID, value)
      groups.set(subject, group)
    }
  }
  return [...groups]
    .filter(([, group]) => new Set(group.values()).size > 1)
    .map(([subject, group]) => ({
      subject,
      observations: [...group].map(([requestID, value]) => ({ requestID, value })),
    }))
}
