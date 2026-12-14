import { Location } from "@opencode/core/location"
import { LSP } from "@opencode/core/lsp/lsp"
import { NonNegativeInt, PositiveInt } from "@opencode/core/schema"
import type { EditorNavigate, EditorNavigation } from "@opencode/schema/filesystem"
import { Redact } from "@opencode/util/redact"
import { Effect } from "effect"
import fs from "node:fs/promises"
import { fileURLToPath } from "node:url"
import { relative, resolveDocument } from "./editor-search"

function empty(status: EditorNavigation["status"]): EditorNavigation {
  return { status, items: [], edits: [], hover: "", truncated: false }
}

function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === "object" && !Array.isArray(value)
}

function localPath(root: string, uri: unknown) {
  if (typeof uri !== "string") return
  try {
    const url = new URL(uri)
    if (url.protocol !== "file:" || url.host || url.search || url.hash) return
    return relative(root, fileURLToPath(url))
  } catch {
    return
  }
}

function position(value: unknown) {
  if (!record(value)) return
  const { line, character } = value
  if (
    typeof line !== "number" ||
    !Number.isSafeInteger(line) ||
    line < 0 ||
    typeof character !== "number" ||
    !Number.isSafeInteger(character) ||
    character < 0
  )
    return
  return { line, character }
}

// LSP positions count UTF-16 units. Never split a surrogate pair.
function document(text: string) {
  const lines = text.split("\n")
  let size = 0
  const starts = lines.map((line) => {
    const start = size
    size += line.length + 1
    return start
  })
  function offset(value: unknown) {
    const at = position(value)
    if (!at || at.line >= lines.length || at.character > lines[at.line].length) return
    const offset = starts[at.line] + at.character
    if (/[\uDC00-\uDFFF]/.test(text.charAt(offset))) return
    return offset
  }
  return { lines, offset }
}

function usable(text: string) {
  return Buffer.byteLength(text) <= 512 * 1024 && !/[\0\r\uD800-\uDFFF]/u.test(text) && !Redact.containsSecret(text)
}

async function read(root: string, input: EditorNavigate, path: string) {
  if (path === input.path) return { original: input.text, text: input.text }
  const file = await resolveDocument(root, path)
  if (!file) return
  const stat = await fs.lstat(file)
  if (stat.size > 512 * 1024 || stat.nlink !== 1 || !stat.isFile()) return
  const bytes = await fs.readFile(file)
  const original = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes)
  const text = original.replace(/^\uFEFF/, "").replaceAll("\r\n", "\n")
  if (!usable(text) || (original.includes("\r\n") && original.replaceAll("\r\n", "").includes("\n"))) return
  return { original, text }
}

function hoverText(value: unknown) {
  if (!record(value)) return ""
  const list = Array.isArray(value.contents) ? value.contents : [value.contents]
  const text = list
    .map((item) => (typeof item === "string" ? item : record(item) && typeof item.value === "string" ? item.value : ""))
    .join("\n\n")
    .trim()
  if (Redact.containsSecret(text)) return ""
  return text
    .replace(/```[^\n]*\n([\s\S]*?)```/g, "$1")
    .trim()
    .slice(0, 4096)
}

async function locations(root: string, input: EditorNavigate, result: unknown): Promise<EditorNavigation> {
  const list = Array.isArray(result) ? result : [result]
  const items: EditorNavigation["items"][number][] = []
  const seen = new Set<string>()
  const sources = new Map<string, ReturnType<typeof document>>()
  let budget = 4 * 1024 * 1024
  for (const loc of list.slice(0, 500)) {
    if (!record(loc)) continue
    const path = localPath(root, loc.targetUri ?? loc.uri)
    const range = loc.targetSelectionRange ?? loc.targetRange ?? loc.range
    const at = record(range) && position(range.start)
    if (!path || !at) continue
    const key = JSON.stringify([path, at.line, at.character])
    if (seen.has(key)) continue
    if (items.length === 100 || budget <= 0) return { ...empty("ready"), items, truncated: true }
    seen.add(key)
    let doc = sources.get(path)
    if (!doc) {
      const file = await read(root, input, path).catch(() => undefined)
      if (!file) continue
      budget -= Buffer.byteLength(file.text)
      doc = document(file.text)
      sources.set(path, doc)
    }
    if (doc.offset(at) === undefined) continue
    items.push({
      path,
      line: PositiveInt.make(at.line + 1),
      character: NonNegativeInt.make(at.character),
      label: doc.lines[at.line].trim().slice(0, 180),
    })
  }
  return { ...empty("ready"), items, truncated: list.length > 500 }
}

// Produce an all-or-nothing preview. Resource operations and partially
// validated multi-file edits must never reach the draft owners.
export async function renamePreview(
  root: string,
  input: EditorNavigate,
  value: unknown,
  version: number,
): Promise<EditorNavigation> {
  const blocked = empty("unsupported")
  if (!record(value) || !input.name || (value.changes && value.documentChanges)) return blocked
  const groups: { uri: unknown; edits: unknown; version?: unknown }[] = []
  if (Array.isArray(value.documentChanges)) {
    for (const change of value.documentChanges) {
      if (!record(change) || change.kind || !record(change.textDocument)) return blocked
      groups.push({ uri: change.textDocument.uri, edits: change.edits, version: change.textDocument.version })
    }
  } else if (record(value.changes)) {
    for (const [uri, edits] of Object.entries(value.changes)) groups.push({ uri, edits })
  }
  if (!groups.length || groups.length > 32) return blocked
  const edits: EditorNavigation["edits"][number][] = []
  let count = 0
  let bytes = 0
  for (const group of groups) {
    const path = localPath(root, group.uri)
    if (!path || !Array.isArray(group.edits) || !group.edits.length || edits.some((item) => item.path === path))
      return blocked
    if (group.version != null && (path !== input.path || group.version !== version)) return blocked
    count += group.edits.length
    if (count > 2000) return blocked
    const source = await read(root, input, path)
    if (!source) return blocked
    const doc = document(source.text)
    const spans: { start: number; end: number; text: string }[] = []
    for (const edit of group.edits) {
      if (
        !record(edit) ||
        !record(edit.range) ||
        edit.annotationId !== undefined ||
        typeof edit.newText !== "string" ||
        !edit.newText.includes(input.name) ||
        /[\r\n\0]/.test(edit.newText) ||
        edit.newText.length > 512
      )
        return blocked
      const start = doc.offset(edit.range.start)
      const end = doc.offset(edit.range.end)
      if (start === undefined || end === undefined || end <= start) return blocked
      spans.push({ start, end, text: edit.newText })
    }
    let cursor = 0
    let text = ""
    for (const edit of spans.sort((a, b) => a.start - b.start)) {
      if (edit.start < cursor) return blocked
      text += source.text.slice(cursor, edit.start) + edit.text
      cursor = edit.end
    }
    text += source.text.slice(cursor)
    bytes += Buffer.byteLength(source.original) + Buffer.byteLength(text)
    if (bytes > 2 * 1024 * 1024 || !usable(text)) return blocked
    if (text !== source.text)
      edits.push({ path, original: source.original, text, count: PositiveInt.make(spans.length) })
  }
  return { ...empty("ready"), edits }
}

export const editorNavigate = (input: EditorNavigate) =>
  Effect.gen(function* () {
    const location = yield* Location.Service
    const root = location.directory
    if (location.workspaceID || !usable(input.text)) return empty("unavailable")
    const line = input.line - 1
    if (document(input.text).offset({ line, character: input.character }) === undefined) return empty("unavailable")
    if (
      input.operation === "rename" &&
      (!input.name || input.name.length > 128 || !/^[$_\p{ID_Start}][$\p{ID_Continue}]*$/u.test(input.name))
    )
      return empty("unsupported")
    const file = yield* Effect.promise(() => resolveDocument(root, input.path))
    if (!file) return empty("unavailable")
    const lsp = yield* LSP.Service
    const result = yield* lsp.navigateDraft(file, input.text, {
      operation: input.operation,
      line,
      character: input.character,
      name: input.name,
    })
    if (typeof result === "string") return empty(result)
    if (input.operation === "hover") return { ...empty("ready"), hover: hoverText(result.value) }
    if (input.operation === "rename")
      return yield* Effect.promise(() => renamePreview(root, input, result.value, result.version))
    return yield* Effect.promise(() => locations(root, input, result.value))
  }).pipe(
    Effect.timeout("15 seconds"),
    Effect.catchCause(() => Effect.succeed(empty("unavailable"))),
  )
