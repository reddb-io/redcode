export * as SubagentCompletion from "./subagent-completion.js"

import { SubagentReview } from "@opencode/schema/subagent-review"
import type { SessionSchema } from "./schema.js"
import { Effect } from "effect"
import type { Job } from "../job.js"
import type { Session } from "../session.js"
import type { SessionMessage } from "./message.js"

export const NO_TEXT = "Subagent completed without a text response."
export const REPORT_LIMIT = 4_000

export type Reply = { text: string; messageID?: SessionMessage.ID }

/** Only the copy sent to the parent is abbreviated. The child message remains readable in pages. */
export function parentReport(childID: SessionSchema.ID, reply: Reply) {
  if (reply.text.length <= REPORT_LIMIT) return reply.text
  const reference = JSON.stringify({ sessionID: childID, messageID: reply.messageID })
  const source =
    reference.length <= REPORT_LIMIT / 2
      ? `Read the child with session_history ${reference}.`
      : "Open the referenced child session to read its messages."
  const marker = `\n\n[Middle omitted from ${Buffer.byteLength(reply.text)} bytes. ${source}]\n\n`
  const side = Math.floor((REPORT_LIMIT - marker.length) / 2)
  let head = side
  let tail = reply.text.length - side
  // Keep UTF-16 surrogate pairs intact at both cuts.
  if ((reply.text.charCodeAt(head) & 0xfc00) === 0xdc00) head--
  if ((reply.text.charCodeAt(tail) & 0xfc00) === 0xdc00) tail++
  return reply.text.slice(0, head) + marker + reply.text.slice(tail)
}

export function text(message: SessionMessage.Info | undefined) {
  if (message?.type !== "assistant") return NO_TEXT
  return (
    message.content
      .filter((part) => part.type === "text")
      .map((part) => part.text)
      .filter((text) => text.length > 0)
      .join("\n\n") || NO_TEXT
  )
}

export const deliver = Effect.fnUntraced(function* (
  sessions: Pick<Session.Interface, "synthetic">,
  jobs: Pick<Job.Interface, "completeBackground">,
  input: Pick<Job.Info, "status" | "output" | "error" | "notificationID" | "cancellationReason"> & {
    recovery: Extract<Job.Recovery, { kind: "subagent" }>
    resume?: boolean
  },
) {
  if (input.status === "running") return
  if (input.cancellationReason === "shutdown") return
  const recovery = input.recovery
  const text =
    input.status === "completed"
      ? (input.output ?? NO_TEXT)
      : input.status === "error"
        ? (input.error ?? "Subagent failed")
        : "Subagent cancelled"
  yield* sessions.synthetic({
    ...(input.notificationID ? { id: input.notificationID } : {}),
    sessionID: recovery.parentSessionID,
    ...(input.resume === false ? { resume: false } : {}),
    description: recovery.description,
    text: `<subagent sessionID="${recovery.childSessionID}" state="${input.status}" description="${recovery.description}">\n${parentReport(recovery.childSessionID, { text })}\n</subagent>`,
    metadata: { source: "subagent", childID: recovery.childSessionID, agent: recovery.agent, state: input.status },
  })
  if (input.notificationID) yield* jobs.completeBackground(input.notificationID)
})

/** Preserve terminal job outcomes separately from the Session's last execution and result review. */
export const record = Effect.fnUntraced(function* (
  sessions: Pick<Session.Interface, "get" | "setMetadata">,
  input: {
    childSessionID: SessionSchema.ID
    promptID?: string
    status: "completed" | "error" | "cancelled"
    error?: string
  },
) {
  if (!input.promptID) return
  const child = yield* sessions
    .get(input.childSessionID)
    .pipe(Effect.catchTag("Session.NotFoundError", () => Effect.succeed(undefined)))
  const brief = SubagentReview.read(child?.metadata)
  if (!child || !brief?.task || brief.task.promptID !== input.promptID) return
  if (
    brief.completion?.promptID === brief.task.promptID &&
    brief.completion.status === input.status &&
    brief.completion.error === input.error?.slice(0, 2_000)
  )
    return
  yield* sessions
    .setMetadata({
      sessionID: child.id,
      metadata: SubagentReview.write(child.metadata, {
        ...brief,
        completion: {
          promptID: brief.task.promptID,
          status: input.status,
          at: Date.now(),
          ...(input.error ? { error: input.error.slice(0, 2_000) } : {}),
        },
      }),
    })
    .pipe(Effect.catchTag("Session.NotFoundError", () => Effect.void))
})
