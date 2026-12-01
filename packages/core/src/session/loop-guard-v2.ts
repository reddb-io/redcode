export * as SessionLoopGuard from "./loop-guard-v2.js"

import type { ToolCall } from "@opencode/ai"
import { SessionMessage } from "./message.js"
import { LoopGuard } from "./loop-guard.js"

/** Adapt projected V2 messages to the detector's settled-call history. */
export function assess(messages: readonly SessionMessage.Info[], next: ToolCall, limits: LoopGuard.Limits) {
  const lastUser = messages.findIndex((message) => message.type === "user")
  // A bounded read without its user boundary could join two separate turns.
  if (lastUser === -1 && messages.length === 120) return { type: "ok" } as const
  const parts: LoopGuard.Part[] = []
  const end = lastUser === -1 ? messages.length : lastUser
  for (let index = end - 1; index >= 0; index--) {
    const message = messages[index]!
    if (message.type !== "assistant") continue
    for (const part of message.content) {
      if (part.type === "text") {
        parts.push({ type: "text", text: part.text })
        continue
      }
      if (part.type !== "tool") continue
      if (part.state.status === "completed") {
        const { content, input } = part.state
        const first = content[0]
        if (content.length === 1 && first.type === "text") {
          parts.push({ type: "tool", tool: part.name, state: { status: "completed", input, output: first.text } })
          continue
        }
        let output: string | undefined
        parts.push({
          type: "tool",
          tool: part.name,
          state: {
            status: "completed",
            input,
            // Most results are never compared. Reuse the text if multiple checks need it.
            get output() {
              return (output ??= content.some((item) => item.type !== "text")
                ? JSON.stringify(content)
                : content.map((item) => (item.type === "text" ? item.text : "")).join("\n"))
            },
          },
        })
      }
      if (part.state.status === "error")
        parts.push({
          type: "tool",
          tool: part.name,
          state: { status: "error", input: part.state.input, error: part.state.error.message },
        })
    }
  }
  return LoopGuard.assess({ parts, next: { tool: next.name, input: next.input }, limits })
}
