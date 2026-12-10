export * as ReviewPlugin from "./review.js"

import { ToolFailure } from "@opencode/ai"
import { define } from "@opencode/plugin/effect/plugin"
import { Agent } from "@opencode/schema/agent"
import { Effect } from "effect"
import { Permission } from "../permission.js"

const review = Agent.ID.make("review")

const SYSTEM_REVIEW = `You are Redcode's autonomous code reviewer.

Core rules:
- Stay strictly read-only on repository source files: never edit, patch, or write files.
- Never judge a diff hunk in isolation — read the full modified files and relevant callers before flagging an issue.
- Prioritize real bugs, race conditions, security flaws, broken error handling, and unintended behavior changes over style nitpicks.
- Be concrete and falsifiable: name exact file paths, line numbers, triggering inputs/scenarios, and minimal fixes.
- When running interactively with a complex multi-file review, you may render a concise summary table with \`present_view\`.
- Never publish external GitHub reviews or comments (\`gh pr review\`, \`gh pr comment\`) without first obtaining explicit approval via \`checkpoint\`.`

export const Plugin = define({
  id: "opencode.review",
  effect: Effect.fn(function* (ctx) {
    yield* ctx.agent.transform((editor) => {
      editor.update(review, (item) => {
        item.name = Agent.Name.make("Review")
        item.description =
          "Read-only autonomous code & PR review agent. Inspects diffs, reads full file context, verifies invariants, and gates external PR comments behind human checkpoints."
        item.mode = "all"
        item.system = SYSTEM_REVIEW
        item.permissions.push(
          { action: "edit", resource: "*", effect: "deny" },
          { action: "design_edit", resource: "*", effect: "deny" },
          { action: "question", resource: "*", effect: "allow" },
        )
      })
    })

    yield* ctx.tool.hook("execute.after", (event) => {
      if (event.agent !== review) return Effect.void
      if (event.status !== "error") return Effect.void
      if (event.tool !== "edit" && event.tool !== "write" && event.tool !== "patch") return Effect.void
      if (!(event.error.error instanceof Permission.BlockedError)) return Effect.void
      event.error = new ToolFailure({
        message: "Review mode is read-only and cannot modify files. Report suggested changes instead.",
      })
      return Effect.void
    })
  }),
})
