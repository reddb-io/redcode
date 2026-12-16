import { FileSystem } from "@opencode/core/filesystem"
import * as Protected from "@opencode/core/filesystem/protected"
import { Location } from "@opencode/core/location"
import { LSP } from "@opencode/core/lsp/lsp"
import { Ripgrep } from "@opencode/core/ripgrep"
import { PositiveInt, RelativePath } from "@opencode/core/schema"
import type { EditorCheck, EditorDiagnostics, EditorResults, EditorSearch } from "@opencode/schema/filesystem"
import { Redact } from "@opencode/util/redact"
import { Effect } from "effect"
import fs from "node:fs/promises"
import path from "node:path"
import { fileURLToPath } from "node:url"

const limit = 100
const unavailable: EditorResults = { status: "unavailable", items: [], truncated: false }

export function relative(root: string, file: string) {
  const name = path.relative(root, path.resolve(root, file)).split(path.sep).join("/")
  if (
    !name ||
    name.length > 4096 ||
    /[:\\\u0000-\u001f]/.test(name) ||
    name.split("/").some((part) => !part || part === ".." || part === "." || part === ".git")
  )
    return
  if (Redact.containsSecret(name)) return
  return RelativePath.make(name)
}

function record(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}

// LSP can return a document tree, SymbolInformation or WorkspaceSymbol.
// Never pass a URI or an absolute language-server path to either editor.
export function editorTargets(root: string) {
  const items: EditorResults["items"][number][] = []
  const seen = new Set<string>()
  let truncated = false
  function add(file: string, line: number, label: string) {
    if (!Number.isSafeInteger(line) || line < 1 || line > 2147483647) return
    const name = relative(root, file)
    if (!name || Redact.containsSecret(label)) return
    const text = label.trim().replace(/\s+/g, " ").slice(0, 240)
    const id = JSON.stringify([name, line, text])
    if (seen.has(id)) return
    if (items.length === limit) {
      truncated = true
      return
    }
    seen.add(id)
    items.push({ path: name, line: PositiveInt.make(line), label: text })
  }

  function symbols(values: readonly unknown[], file?: string, filter = "") {
    const stack = values.slice().reverse()
    const query = filter.toLowerCase()
    while (stack.length && !truncated) {
      const item = stack.pop()
      if (!record(item)) continue
      if (Array.isArray(item.children)) {
        for (let i = item.children.length - 1; i >= 0; i--) stack.push(item.children[i])
      }
      if (typeof item.name !== "string" || !item.name.toLowerCase().includes(query)) continue
      const location = record(item.location) ? item.location : undefined
      const range = location?.range ?? item.selectionRange ?? item.range
      if (!record(range) || !record(range.start) || typeof range.start.line !== "number") continue
      let target = file
      if (location) {
        if (typeof location.uri !== "string") continue
        try {
          const url = new URL(location.uri)
          if (url.protocol !== "file:" || url.host) continue
          target = fileURLToPath(url)
        } catch {
          continue
        }
      }
      if (target && (!file || path.relative(file, target) === "")) add(target, range.start.line + 1, item.name)
    }
  }
  function result(): EditorResults {
    return { status: "ready", items, truncated }
  }
  return { add, symbols, result }
}

export async function resolveDocument(root: string, name: string) {
  if (relative(root, name) !== name) return
  const file = path.resolve(root, name)
  const [base, actual, stat] = await Promise.all([fs.realpath(root), fs.realpath(file), fs.stat(file)])
  if (stat.isFile() && stat.size <= 2 * 1024 * 1024 && relative(base, actual) === name) return file
}

const unchecked: EditorDiagnostics = { status: "unavailable", items: [], truncated: false }

export const editorCheck = (input: EditorCheck) =>
  Effect.gen(function* () {
    const location = yield* Location.Service
    if (
      location.workspaceID ||
      Buffer.byteLength(input.text) > 512 * 1024 ||
      /[\r\0\uD800-\uDFFF]/u.test(input.text) ||
      Redact.containsSecret(input.text)
    )
      return unchecked
    const file = yield* Effect.promise(() => resolveDocument(location.directory, input.path))
    if (!file) return unchecked
    const lsp = yield* LSP.Service
    const issues = yield* lsp.checkDraft(file, input.text)
    if (typeof issues === "string") return { ...unchecked, status: issues }
    const items: EditorDiagnostics["items"][number][] = []
    const lines = input.text.split("\n").length
    for (const issue of issues) {
      const line = issue.range.start.line + 1
      if (!Number.isSafeInteger(line) || line < 1 || line > lines || Redact.containsSecret(issue.message)) continue
      if (items.length === limit) return { status: "ready", items, truncated: true } satisfies EditorDiagnostics
      items.push({
        line: PositiveInt.make(line),
        message: issue.message.trim().replace(/\s+/g, " ").slice(0, 240),
        severity: issue.severity === 1 ? "error" : issue.severity === 2 ? "warning" : "info",
      })
    }
    return { status: "ready", items, truncated: false } satisfies EditorDiagnostics
  }).pipe(
    Effect.timeout("15 seconds"),
    Effect.catchCause(() => Effect.succeed(unchecked)),
  )

export const editorSearch = (input: EditorSearch) =>
  Effect.gen(function* () {
    const location = yield* Location.Service
    const root = location.directory
    const query = input.query.trim()
    if (location.workspaceID || query.length > 512 || /[\r\n\0]/.test(query) || Redact.containsSecret(query))
      return unavailable
    const targets = editorTargets(root)
    if (input.kind === "files") {
      // The fuzzy indexes deliberately return no matches for an empty query.
      // Populate the opening picker without indexing the entire workspace.
      if (!query) {
        const rg = yield* Ripgrep.Service
        const entries = yield* rg.find({
          cwd: root,
          pattern: "*",
          limit: limit + 1,
          exclude: Protected.isHome(root) ? [...Protected.names()].map((name) => `${name}/**`) : undefined,
        })
        for (const entry of entries) targets.add(entry.path, 1, "")
        return targets.result()
      }
      const files = yield* FileSystem.Service
      const result = yield* files.find({ query, type: "file", limit: PositiveInt.make(limit + 1) })
      for (const entry of result) targets.add(entry.path, 1, "")
      return targets.result()
    }
    if (input.kind === "text") {
      if (!query) return targets.result()
      const rg = yield* Ripgrep.Service
      const rows = yield* rg.grep({ cwd: root, pattern: query, literal: true, caseSensitive: false, limit: limit + 1 })
      for (const row of rows) targets.add(row.entry.path, row.line, row.text)
      return targets.result()
    }

    const lsp = yield* LSP.Service
    const noServer: EditorResults = { ...unavailable, status: "no-server" }
    if (input.kind === "symbols") {
      const values = yield* lsp.request("workspaceSymbol", { file: root, line: 0, character: 0, query })
      if (!values.length && !(yield* lsp.status()).some((server) => server.status === "connected")) return noServer
      targets.symbols(values)
      return targets.result()
    }

    const name = input.path
    if (!name) return unavailable
    const file = yield* Effect.promise(() => resolveDocument(root, name))
    if (!file) return unavailable
    if (!(yield* lsp.hasClients(file))) return noServer
    if (input.kind === "outline") {
      targets.symbols(yield* lsp.request("documentSymbol", { file, line: 0, character: 0 }), file, query)
    } else {
      yield* lsp.touchFile(file, "full")
      const diagnostics = yield* lsp.diagnostics()
      for (const [name, issues] of Object.entries(diagnostics)) {
        if (path.relative(file, name) !== "") continue
        for (const issue of issues) {
          if (!issue.message.toLowerCase().includes(query.toLowerCase())) continue
          const level = issue.severity === 1 ? "Error" : issue.severity === 2 ? "Warning" : "Info"
          targets.add(file, issue.range.start.line + 1, level + " · " + issue.message)
        }
      }
    }
    return targets.result()
  }).pipe(
    Effect.timeout("30 seconds"),
    Effect.catchCause(() => Effect.succeed(unavailable)),
  )
