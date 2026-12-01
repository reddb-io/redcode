export * as ToolOutput from "./tool-output.js"

import path from "path"
import type { Tool } from "./tool.js"
import { Context, Duration, Effect, Layer, Schedule } from "effect"
import { makeGlobalNode, makeLocationNode } from "@opencode/util/effect/app-node"
import { FSUtil } from "@opencode/util/fs-util"
import { Global } from "@opencode/util/global"
import { FileRetention } from "./file-retention.js"
import { Identifier } from "./id/id.js"
import { State } from "./state.js"

export const MAX_LINES = 2_000
export const MAX_BYTES = 50 * 1024 // 50 KiB
export const RETENTION = Duration.days(7)
export const DIRECTORY = "tool-output"

type Result = Tool.NormalizedResult

type Limits = {
  maxLines: number
  maxBytes: number
}

export type Editor = {
  configure: (limits: Partial<Limits>) => void
}

export interface Interface extends State.Transformable<Editor> {
  readonly truncate: (result: Result) => Effect.Effect<Result>
  readonly cleanup: () => Effect.Effect<void>
}

export class Service extends Context.Service<Service, Interface>()("@opencode/ToolOutput") {}

const cleanup = Effect.fn("ToolOutput.cleanup")(function* (fs: FSUtil.Interface, directory: string) {
  const entries = yield* fs.readDirectory(directory).pipe(
    Effect.map((entries) => entries.filter((entry) => /^tool_[0-9a-f]{12}/.test(entry))),
    Effect.orElseSucceed(() => []),
  )
  yield* FileRetention.cleanup(
    fs,
    entries.map((entry) => path.join(directory, entry)),
    RETENTION,
  )
})

const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const fs = yield* FSUtil.Service
    const global = yield* Global.Service
    const directory = path.join(global.data, DIRECTORY)
    const state = State.create<Limits, Editor>({
      name: "tool-output",
      initial: () => ({ maxLines: MAX_LINES, maxBytes: MAX_BYTES }),
      editor: (editor) => ({
        configure: (limits) => {
          if (limits.maxLines !== undefined) editor.maxLines = limits.maxLines
          if (limits.maxBytes !== undefined) editor.maxBytes = limits.maxBytes
        },
      }),
    })

    const truncate = Effect.fnUntraced(function* (result: Result) {
      if (result.metadata?.truncated !== undefined) return result
      const content = result.content
      const text = content.flatMap((item) => (item.type === "text" ? [item.text] : [])).join("\n")
      const limits = state.get()
      const fitsBytes = text.length <= limits.maxBytes && Buffer.byteLength(text, "utf-8") <= limits.maxBytes
      let lineCount = 0
      let kept = 0
      let previewEnd = 0
      let used = 0
      let start = 0
      let maxLines = Math.trunc(limits.maxLines)
      do {
        const next = text.indexOf("\n", start)
        const end = next === -1 ? text.length : next
        lineCount++
        if (kept < maxLines) {
          const separator = kept > 0 ? 1 : 0
          const available = limits.maxBytes - used - separator
          const length = end - start
          // UTF-8 is at least one byte per UTF-16 code unit, so a long line can fail without a slice.
          const lineBytes =
            !fitsBytes && length <= available ? Buffer.byteLength(text.slice(start, end), "utf-8") : length
          if (!fitsBytes && lineBytes > available) maxLines = kept
          else {
            kept++
            previewEnd = end
            used += separator + lineBytes
          }
        }
        start = end + 1
      } while (start < text.length)
      if (lineCount <= limits.maxLines && fitsBytes)
        return { ...result, metadata: { ...result.metadata, truncated: false } }
      const target = path.join(directory, Identifier.ascending("tool"))
      // A full disk or an unwritable data directory must not fail a tool call that already succeeded:
      // the bounded preview is still returned, only without a path to the full output.
      const file = yield* fs.ensureDir(directory).pipe(
        Effect.andThen(fs.writeFileString(target, text)),
        Effect.as(target),
        Effect.catch((error) =>
          Effect.logWarning("Failed to save truncated tool output", { error }).pipe(Effect.as(undefined)),
        ),
      )
      const shown = kept > 0 ? `lines 1-${kept}` : "0 lines"
      const marker = file
        ? `[showing ${shown} of ${lineCount}; full output saved to ${file}]`
        : `[showing ${shown} of ${lineCount}; the full output could not be saved, so the rest is lost]`
      const bounded: Tool.Content[] = []
      let remaining = previewEnd
      let seenText = false
      let marked = false
      for (const item of content) {
        if (item.type === "file") {
          bounded.push(item)
          continue
        }
        if (seenText && remaining > 0) remaining--
        seenText = true
        if (remaining >= item.text.length) {
          bounded.push(item)
          remaining -= item.text.length
          continue
        }
        if (remaining > 0) bounded.push({ ...item, text: item.text.slice(0, remaining) })
        if (!marked) bounded.push({ type: "text", text: marker })
        remaining = 0
        marked = true
      }
      if (!marked) bounded.push({ type: "text", text: marker })
      return {
        ...result,
        content: bounded,
        metadata: { ...result.metadata, truncated: true, ...(file ? { outputPath: file } : {}) },
      }
    })

    return Service.of({
      transform: state.transform,
      reload: state.reload,
      truncate,
      cleanup: () => cleanup(fs, directory),
    })
  }),
)

const cleanupLayer = Layer.effectDiscard(
  Effect.gen(function* () {
    const fs = yield* FSUtil.Service
    const global = yield* Global.Service
    yield* cleanup(fs, path.join(global.data, DIRECTORY)).pipe(
      Effect.repeat(Schedule.spaced(Duration.hours(1))),
      Effect.forkScoped,
    )
  }),
)

const cleanupNode = makeGlobalNode({
  name: "tool-output-cleanup",
  layer: cleanupLayer,
  deps: [FSUtil.node, Global.node],
})

export const node = makeLocationNode({
  service: Service,
  layer,
  deps: [FSUtil.node, Global.node, cleanupNode],
})
