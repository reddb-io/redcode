export * as CheckpointTool from "./checkpoint.js"

import type { Context } from "@opencode/plugin/effect/plugin"
import { ToolFailure } from "@opencode/ai"
import { optional } from "@opencode/schema/schema"
import { Effect, Schema } from "effect"
import { Form as FormService } from "../../form.js"
import { Permission } from "../../permission.js"
import { QuestionTool } from "./question.js"

export const name = "checkpoint"

export const description = `Pause at a milestone and present a structured review checkpoint card before continuing.

Usage notes:
- Use \`checkpoint\` before irreversible actions, after completing a major phase, or when handing off a milestone for user sign-off.
- Include a concise markdown \`summary\`, optional \`checklist\` items showing verification status, and affected \`files\`.
- The user can Approve, Request changes (with feedback), or Reject. Act strictly on the returned decision.`

export const ChecklistItem = Schema.Struct({
  label: Schema.String.check(Schema.isMinLength(1)),
  status: Schema.Literals(["done", "pending", "warning"]),
})
export type ChecklistItem = typeof ChecklistItem.Type

export const Decision = Schema.Literals(["approve", "request_changes", "reject"])
export type Decision = typeof Decision.Type

export const Input = Schema.Struct({
  title: Schema.String.check(Schema.isMinLength(1)).annotate({ description: "Short checkpoint heading" }),
  summary: Schema.String.check(Schema.isMinLength(1)).annotate({
    description: "Markdown summary of completed work or proposed next action",
  }),
  checklist: optional(
    Schema.Array(ChecklistItem).annotate({ description: "Optional verification items shown on the checkpoint card" }),
  ),
  files: optional(
    Schema.Array(Schema.String.check(Schema.isMinLength(1))).annotate({
      description: "Optional list of relevant file paths",
    }),
  ),
  approveLabel: optional(
    Schema.String.check(Schema.isMinLength(1)).annotate({ description: "Custom label for the primary approve button" }),
  ),
  rejectLabel: optional(
    Schema.String.check(Schema.isMinLength(1)).annotate({ description: "Custom label for the reject button" }),
  ),
})
export type Input = typeof Input.Type

export const Output = Schema.Struct({
  decision: Decision,
  note: optional(Schema.String),
})
export type Output = typeof Output.Type

export function toModelContent(title: string, decision: Decision, note?: string) {
  const verdict =
    decision === "approve"
      ? "approved"
      : decision === "request_changes"
        ? "requested changes on"
        : "rejected"
  return note?.trim()
    ? `User ${verdict} checkpoint "${title}". Note: ${note.trim()}`
    : `User ${verdict} checkpoint "${title}".`
}

export const Plugin = {
  id: "opencode.tool.checkpoint",
  effect: Effect.fn("CheckpointTool.Plugin")(function* (ctx: Context) {
    const forms = yield* FormService.Service
    const permission = yield* Permission.Service

    yield* ctx.tool
      .transform((editor) =>
        editor.add({
          name,
          options: { codemode: false },
          description,
          input: Input,
          output: Output,
          execute: (input, context) =>
            permission
              .assert({
                action: "question",
                resources: ["*"],
                sessionID: context.sessionID,
                agent: context.agent,
                source: { type: "tool", messageID: context.messageID, id: context.id },
              })
              .pipe(
                Effect.mapError((error) => new ToolFailure({ message: "Permission denied: checkpoint", error })),
                Effect.andThen(
                  forms
                    .ask({
                      sessionID: context.sessionID,
                      title: input.title,
                      metadata: {
                        kind: "checkpoint",
                        summary: input.summary,
                        ...(input.checklist?.length ? { checklist: input.checklist } : {}),
                        ...(input.files?.length ? { files: input.files } : {}),
                        ...(input.approveLabel ? { approveLabel: input.approveLabel } : {}),
                        ...(input.rejectLabel ? { rejectLabel: input.rejectLabel } : {}),
                        tool: { messageID: context.messageID, id: context.id },
                      },
                      fields: [
                        {
                          key: "decision",
                          title: "Decision",
                          description: input.summary,
                          type: "string",
                          required: true,
                          custom: false,
                          options: [
                            { value: "approve", label: input.approveLabel ?? "Approve & continue" },
                            { value: "request_changes", label: "Request changes" },
                            { value: "reject", label: input.rejectLabel ?? "Reject" },
                          ],
                        },
                        {
                          key: "note",
                          title: "Note (optional)",
                          description: "Feedback or instructions when requesting changes or rejecting",
                          type: "string",
                          required: false,
                        },
                      ],
                    })
                    .pipe(Effect.orDie),
                ),
                Effect.flatMap((state) => {
                  if (state.status === "cancelled" && state.message !== undefined)
                    return Effect.fail(new ToolFailure({ message: state.message }))
                  if (state.status === "cancelled") return Effect.die(new QuestionTool.CancelledError())
                  const raw = state.answer.decision
                  const decision: Decision =
                    raw === "approve" || raw === "request_changes" || raw === "reject" ? raw : "reject"
                  const note = typeof state.answer.note === "string" && state.answer.note.trim() ? state.answer.note.trim() : undefined
                  const output: Output = { decision, ...(note ? { note } : {}) }
                  return Effect.succeed({
                    output,
                    content: toModelContent(input.title, decision, note),
                    metadata: {
                      title: input.title,
                      summary: input.summary,
                      ...(input.checklist?.length ? { checklist: input.checklist } : {}),
                      ...(input.files?.length ? { files: input.files } : {}),
                      decision,
                      ...(note ? { note } : {}),
                    },
                  })
                }),
              ),
        }),
      )
      .pipe(Effect.orDie)
  }),
}
