import { Redact } from "@opencode/util/redact"
import type { LineRange } from "../sdk"

export type SourceRange = { start: number; end: number; before?: string[] }
export type Snapshot = { original: string; text: string }
export type ReviewDraft = Snapshot & { history?: unknown; staged?: boolean }

export function uniformEndings(raw: string) {
  return !raw.includes("\r\n") || !raw.replaceAll("\r\n", "").includes("\n")
}

export function recoverable(snapshot: Snapshot) {
  if (!uniformEndings(snapshot.original) || snapshot.text.includes("\r")) return false
  return [snapshot.original, snapshot.text].every(
    (text) =>
      text.length <= 2 * 1024 * 1024 &&
      !/[\uD800-\uDFFF]/u.test(text) &&
      sourceText(new TextEncoder().encode(text)) !== undefined,
  )
}
export type SourceDocument = { text: string; changes: SourceRange[]; index: number }

export function sourcePath(file: string) {
  const path = file.replaceAll("\\", "/").replace(/^\.\//, "")

  if (/[:\u0000-\u001f]/.test(path) || path.split("/").some((part) => !part || part === "." || part === "..")) return

  return path
}

export function sourceText(bytes: Uint8Array) {
  if (bytes.length > 2 * 1024 * 1024 || bytes.includes(0)) return

  const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes).replaceAll("\r\n", "\n")

  if (text.includes("\r") || Redact.containsSecret(text)) return

  return text
}

// Only trust complete unified hunks whose entire new side matches the current source.
// Synthesized headers and visual line numbers never participate in navigation.
function changesIn(text: string, patch: string, selection?: LineRange) {
  const lines = text.split("\n")

  if (lines.at(-1) === "") lines.pop()
  const changes: SourceRange[] = []
  const requested = selection && {
    start: Math.min(selection.start, selection.end),
    end: Math.max(selection.start, selection.end),
  }
  const rows = patch
    .replaceAll("\r\n", "\n")
    .replace(/^\uFEFF/, "")
    .split("\n")

  if (rows.at(-1) === "") rows.pop()
  let cursor = rows.findIndex((row) => row.startsWith("@@ "))
  let previous = 0
  let index = requested ? -1 : 0

  if (cursor < 0 || selection?.side === "deletions" || selection?.endSide === "deletions") return

  while (cursor < rows.length) {
    const header = /^@@ -\d+(?:,(\d+))? \+(\d+)(?:,(\d+))? @@(?: .*|)$/.exec(rows[cursor++])

    if (!header) return
    const start = Number(header[2])
    const count = Number(header[3] ?? 1)

    if (count && (start <= previous || start + count - 1 > lines.length)) return
    let next = start
    let old = 0
    let adding = false
    let removed: string[] = []

    while (cursor < rows.length && !rows[cursor].startsWith("@@ ")) {
      const row = rows[cursor++]

      if (row === "\\ No newline at end of file") continue
      if (row.startsWith("-")) {
        old++
        removed.push(row.slice(1))
        adding = false
        continue
      }
      if (!row.startsWith(" ") && !row.startsWith("+")) return
      if (lines[next - 1] !== row.slice(1)) return
      if (row.startsWith(" ")) {
        old++
        removed = []
        adding = false
      } else {
        if (adding) changes[changes.length - 1].end = next
        else {
          changes.push({ start: next, end: next, before: removed })
          removed = []
        }
        adding = true
      }
      next++
    }
    if (old !== Number(header[1] ?? 1) || next !== start + count) return
    if (count) previous = next - 1
    if (requested && requested.start >= start && requested.end < next) {
      index = changes.findIndex((change) => change.end >= requested.start)
      if (index < 0) index = changes.length
      if (changes[index]?.start === requested.start && changes[index]?.end === requested.end) continue
      changes.splice(index, 0, requested)
    }
  }
  if (index < 0) return

  return { changes, index }
}

export function sourceDocument(text: string, patch: string, selection?: LineRange): SourceDocument {
  return { text, ...(changesIn(text, patch, selection) ?? { changes: [], index: 0 }) }
}

// The working tree already contains the additions. Reverting is an explicit edit
// of the draft, scoped to one complete, verified group of changed lines.
export function inverseEdit(text: string, range: SourceRange) {
  if (!range.before) return
  const lines = text.split("\n")
  const from = lines.slice(0, range.start - 1).reduce((offset, line) => offset + line.length + 1, 0)
  const to = from + lines.slice(range.start - 1, range.end).join("\n").length

  return { from, to: range.before.length === 0 && to < text.length ? to + 1 : to, insert: range.before.join("\n") }
}
