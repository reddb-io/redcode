export * as FormTool from "./form.js"

import type { Context } from "@opencode/plugin/effect/plugin"
import { ToolFailure } from "@opencode/ai"
import { Form } from "@opencode/schema/form"
import { optional } from "@opencode/schema/schema"
import { Effect, Schema } from "effect"
import { Form as FormService } from "../../form.js"
import { Permission } from "../../permission.js"
import { QuestionTool } from "./question.js"

export const name = "ask_form"

const CREDENTIAL_KEY = /password|passphrase|secret|token|api[_ -]?key|credential|private[_ -]?key/i

export const description = `Use this tool when you need structured typed configuration or parameters from the user (booleans, numbers, multi-select options, text fields with defaults/validation, or conditional fields).

Usage notes:
- Use \`question\` for quick multiple-choice architectural or product decisions.
- Use \`ask_form\` when collecting structured settings, thresholds, toggles, or multi-field parameters.
- Never request passwords, API keys, tokens, or secrets with \`ask_form\`; use \`vault_request\` so secrets stay out of conversation context.`

const InputField = Schema.Union([
  Form.StringField,
  Form.NumberField,
  Form.IntegerField,
  Form.BooleanField,
  Form.MultiselectField,
]).pipe(Schema.toTaggedUnion("type"))

export const Input = Schema.Struct({
  title: Schema.String.check(Schema.isMinLength(1)).annotate({ description: "Short form title shown to the user" }),
  description: optional(Schema.String.annotate({ description: "Optional explanation of why these inputs are needed" })),
  fields: Schema.NonEmptyArray(InputField).annotate({ description: "Ordered typed form fields" }),
})
export type Input = typeof Input.Type

export const Output = Schema.Struct({
  answers: Form.Answer,
})
export type Output = typeof Output.Type

export function hasCredentialField(fields: ReadonlyArray<typeof InputField.Type>) {
  return fields.find(
    (field) =>
      CREDENTIAL_KEY.test(field.key) ||
      (field.title !== undefined && CREDENTIAL_KEY.test(field.title)) ||
      (field.description !== undefined && CREDENTIAL_KEY.test(field.description)),
  )
}

export function toModelContent(title: string, fields: ReadonlyArray<typeof InputField.Type>, answers: Form.Answer) {
  const lines = fields.map((field) => {
    const label = field.title?.trim() || field.key
    const value = answers[field.key]
    const formatted =
      value === undefined ? "Unanswered" : Array.isArray(value) ? value.join(", ") || "None" : String(value)
    return `- ${label} (${field.key}): ${formatted}`
  })
  return `User submitted form "${title}":\n${lines.join("\n")}`
}

export const Plugin = {
  id: "opencode.tool.form",
  effect: Effect.fn("FormTool.Plugin")(function* (ctx: Context) {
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
          execute: (input, context) => {
            const secret = hasCredentialField(input.fields)
            if (secret)
              return Effect.fail(
                new ToolFailure({
                  message: `Field "${secret.key}" looks like a secret or credential. Use vault_request instead of ask_form.`,
                }),
              )
            return permission
              .assert({
                action: "question",
                resources: ["*"],
                sessionID: context.sessionID,
                agent: context.agent,
                source: { type: "tool", messageID: context.messageID, id: context.id },
              })
              .pipe(
                Effect.mapError((error) => new ToolFailure({ message: "Permission denied: ask_form", error })),
                Effect.andThen(
                  forms
                    .ask({
                      sessionID: context.sessionID,
                      title: input.title,
                      metadata: {
                        kind: "form",
                        ...(input.description ? { message: input.description } : {}),
                        tool: { messageID: context.messageID, id: context.id },
                      },
                      fields: input.fields,
                    })
                    .pipe(Effect.orDie),
                ),
                Effect.flatMap((state) => {
                  if (state.status === "cancelled" && state.message !== undefined)
                    return Effect.fail(new ToolFailure({ message: state.message }))
                  if (state.status === "cancelled") return Effect.die(new QuestionTool.CancelledError())
                  const output = { answers: state.answer }
                  return Effect.succeed({
                    output,
                    content: toModelContent(input.title, input.fields, state.answer),
                    metadata: {
                      title: input.title,
                      fields: input.fields.map((field) => ({ key: field.key, title: field.title ?? field.key })),
                      answers: state.answer,
                    },
                  })
                }),
              )
          },
        }),
      )
      .pipe(Effect.orDie)
  }),
}
