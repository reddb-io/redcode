export * as PresentViewTool from "./present-view.js"

import type { Context } from "@opencode/plugin/effect/plugin"
import { ToolFailure } from "@opencode/ai"
import { optional } from "@opencode/schema/schema"
import { Effect, Schema } from "effect"

export const name = "present_view"

export const MAX_HTML_BYTES = 256 * 1024
export const DEFAULT_HEIGHT = 320
export const MIN_HEIGHT = 120
export const MAX_HEIGHT = 900

export const description = `Render an inline sandboxed interactive HTML/SVG widget directly in the conversation thread without requiring an external MCP server.

Usage notes:
- Great for architecture diagrams (SVG), comparison tables, interactive visualizers, diff previews, charts, or structured dashboards.
- The widget runs inside a strict CSP sandbox (no network access, no host DOM/cookies, inline scripts/styles/SVG/data URLs allowed).
- Always provide a clear \`title\` and a concise text \`summary\` so CLI, TUI, and ACP clients still convey the core insight.
- Keep HTML self-contained and under 256 KiB.`

export const Input = Schema.Struct({
  title: Schema.String.check(Schema.isMinLength(1)).annotate({ description: "Short widget title shown in the thread card" }),
  summary: optional(
    Schema.String.annotate({ description: "Concise text fallback summarizing what the view shows for non-GUI clients" }),
  ),
  html: Schema.String.check(Schema.isMinLength(1)).annotate({
    description: "Self-contained HTML/SVG document or fragment rendered inside a strict CSP sandbox",
  }),
  height: optional(
    Schema.Int.check(Schema.isBetween({ minimum: MIN_HEIGHT, maximum: MAX_HEIGHT })).annotate({
      description: `Initial height in pixels (${MIN_HEIGHT}-${MAX_HEIGHT}, default ${DEFAULT_HEIGHT})`,
    }),
  ),
  data: optional(
    Schema.Json.annotate({
      description: "Optional structured JSON payload delivered to scripts via the MCP Apps read-only bridge",
    }),
  ),
})
export type Input = typeof Input.Type

export const Output = Schema.Struct({
  title: Schema.String,
  summary: optional(Schema.String),
  bytes: Schema.Int,
})
export type Output = typeof Output.Type

export function validateHtmlSize(html: string) {
  const bytes = Buffer.byteLength(html, "utf8")
  if (bytes > MAX_HTML_BYTES)
    return {
      ok: false as const,
      bytes,
      message: `present_view HTML exceeds the ${MAX_HTML_BYTES} byte limit (${bytes} bytes). Reduce markup size.`,
    }
  return { ok: true as const, bytes }
}

export const Plugin = {
  id: "opencode.tool.present-view",
  effect: Effect.fn("PresentViewTool.Plugin")(function* (ctx: Context) {
    yield* ctx.tool
      .transform((editor) =>
        editor.add({
          name,
          options: { codemode: false },
          description,
          input: Input,
          output: Output,
          execute: (input) => {
            const check = validateHtmlSize(input.html)
            if (!check.ok) return Effect.fail(new ToolFailure({ message: check.message }))
            const summary = input.summary?.trim() || undefined
            const height = input.height ?? DEFAULT_HEIGHT
            const output: Output = {
              title: input.title,
              ...(summary ? { summary } : {}),
              bytes: check.bytes,
            }
            const content = summary
              ? `Presented inline view "${input.title}": ${summary}`
              : `Presented inline view "${input.title}".`
            return Effect.succeed({
              output,
              content,
              metadata: {
                widget: {
                  title: input.title,
                  ...(summary ? { summary } : {}),
                  html: input.html,
                  height,
                  ...(input.data !== undefined ? { data: input.data } : {}),
                },
              },
            })
          },
        }),
      )
      .pipe(Effect.orDie)
  }),
}
