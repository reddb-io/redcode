export * as ExternalDelegationTool from "./external-delegation.js"

import { ToolFailure } from "@opencode/ai"
import { delegationSnapshot } from "@opencode/util/delegation-activity"
import type { Context } from "@opencode/plugin/effect/plugin"
import { Effect, Schema } from "effect"
import { createHash } from "node:crypto"
import { ExternalDelegation } from "../../external-delegation.js"
import { Permission } from "../../permission.js"

const Input = Schema.Struct({
  action: Schema.Literals(["delegate", "status", "cancel"]),
  driver: Schema.optionalKey(Schema.Literals(["codex", "claude", "acp", "antigravity"])),
  task: Schema.optionalKey(Schema.String),
  taskID: Schema.optionalKey(Schema.String),
})

export const Plugin = {
  id: "redcode.tool.external-delegation",
  effect: Effect.fn("ExternalDelegationTool.Plugin")(function* (ctx: Context) {
    const gateway = yield* ExternalDelegation.Service
    const permission = yield* Permission.Service
    yield* ctx.tool
      .transform((editor) =>
        editor.add({
          name: "external_delegate",
          description:
            "Use subagent for native Redcode workers. Use external_delegate when the task calls for the configured Codex or Claude executor on this host and checkout. Honor the selected executor; report an unavailable target. Include the objective, scope, completion check and evidence to return in task. When delegates examine the same contract, ask each for a line Finding[shared subject] = observed value in its final report. Independent delegates can start in the same turn. For a combined delivery, bind the returned taskIDs in externalInputs on the integration todo with the parent integration test command, then use task_reconcile to compare the reports and verify the combined result. After cancelling and delegating again, replace the cancelled taskID on the open todo and keep sibling IDs. Results arrive automatically; use status for diagnosis and cancel for work no longer needed.",
          input: Input,
          output: Schema.String,
          options: { codemode: false },
          execute: (input, context) =>
            Effect.gen(function* () {
              const adapter = gateway.get()
              if (!adapter)
                return yield* new ToolFailure({ message: "External harness delegation is unavailable in this host" })
              if (input.action === "delegate") {
                if (!input.driver || !input.task?.trim())
                  return yield* new ToolFailure({ message: "Provide driver and task" })
                yield* permission
                  .assert({
                    action: "external_delegate",
                    resources: [input.driver],
                    save: [input.driver],
                    sessionID: context.sessionID,
                    agent: context.agent,
                    source: { type: "tool", messageID: context.messageID, id: context.id },
                  })
                  .pipe(Effect.mapError((error) => new ToolFailure({ message: "Delegation denied", error })))
                const result = yield* Effect.tryPromise({
                  try: () =>
                    adapter.delegate(context.sessionID, ctx.location.directory, {
                      requestID: `native:${createHash("sha256")
                        .update(JSON.stringify([context.sessionID, context.messageID, context.id]))
                        .digest("hex")}`,
                      driver: input.driver!,
                      task: input.task!,
                    }),
                  catch: (error) =>
                    new ToolFailure({ message: error instanceof Error ? error.message : "Delegation failed" }),
                })
                const text = JSON.stringify(result)
                const delegation = delegationSnapshot(result)
                return { output: text, content: text, ...(delegation && { metadata: { delegation } }) }
              }
              if (!input.taskID) return yield* new ToolFailure({ message: "Provide taskID" })
              if (input.action === "cancel")
                yield* permission
                  .assert({
                    action: "external_delegate",
                    resources: ["cancel"],
                    save: ["cancel"],
                    sessionID: context.sessionID,
                    agent: context.agent,
                    source: { type: "tool", messageID: context.messageID, id: context.id },
                  })
                  .pipe(Effect.mapError((error) => new ToolFailure({ message: "Cancellation denied", error })))
              const result = yield* Effect.tryPromise({
                try: async () =>
                  input.action === "status"
                    ? adapter.status(context.sessionID, input.taskID!)
                    : adapter.cancel(context.sessionID, input.taskID!),
                catch: (error) =>
                  new ToolFailure({ message: error instanceof Error ? error.message : "Delegation request failed" }),
              })
              const text = JSON.stringify(result)
              const delegation = delegationSnapshot(result)
              return { output: text, content: text, ...(delegation && { metadata: { delegation } }) }
            }),
        }),
      )
      .pipe(Effect.orDie)
  }),
}
