import { EditorState } from "@codemirror/state"
import { EditorView, lineNumbers } from "@codemirror/view"
import { history, undo, redo } from "@codemirror/commands"
import suite from "./cases.json"
import review from "./review.json"

type EditCase = {
  name: string
  source: string
  from16: number
  to16: number
  insert: string
  expected: string | null
  prefixLines?: number
  baseVersion?: number
}

function reviewCases(lines: string[]) {
  let projection = ""
  const spans = review.excerpts.map(({ id, line }, index) => {
    const file = review.files.find((file) => file.id === id)
    if (!file) throw new Error("Unknown file")
    const doc = EditorState.create({ doc: file.text }).doc
    const source = doc.line(line + 1)
    if (index) projection += review.separator
    const start = projection.length
    projection += source.text
    return { file, start, end: projection.length, source: source.from }
  })
  if (projection !== review.projection) throw new Error("Projection differs from the review")
  const cases: EditCase[] = []
  for (const p of review.cases) {
    const span = spans.find((item) => p.from16 <= p.to16 && p.from16 >= item.start && p.to16 <= item.end)
    const reason = !span ? "boundary" : span.file.version !== p.baseVersion ? "stale" : undefined
    if (reason !== p.reject) throw new Error("Unexpected review decision: " + p.name)
    if (!span || reason) {
      lines.push("PASS rejected " + p.name)
      continue
    }
    if (span.file.id !== p.target || p.expected === undefined) throw new Error("Wrong file: " + p.name)
    cases.push({
      name: p.name,
      source: span.file.text,
      from16: span.source + (p.from16 - span.start),
      to16: span.source + (p.to16 - span.start),
      insert: p.insert,
      expected: p.expected,
    })
  }
  return cases
}

function boundary(doc: string, index: number) {
  return (
    index >= 0 &&
    index <= doc.length &&
    !(index && index < doc.length && doc.charCodeAt(index) >= 0xdc00 && doc.charCodeAt(index) <= 0xdfff)
  )
}

async function run() {
  const lines: string[] = []
  const cases: EditCase[] = [...suite.cases, ...reviewCases(lines)]
  for (const entry of cases) {
    const eol = entry.source.includes("\r\n") ? "\r\n" : "\n"
    const rest = entry.source.replaceAll("\r\n", "")
    const prefix = suite.prefix.repeat(entry.prefixLines ?? 0)
    const doc = prefix + entry.source.replaceAll("\r\n", "\n")
    const from = prefix.length + entry.from16
    const to = prefix.length + entry.to16
    if (
      (entry.baseVersion ?? suite.version) !== suite.version ||
      from > to ||
      rest.includes("\r") ||
      (eol === "\r\n" && rest.includes("\n")) ||
      !boundary(doc, from) ||
      !boundary(doc, to)
    ) {
      if (entry.expected !== null) throw new Error("Unexpected rejection: " + entry.name)
      lines.push("PASS rejected " + entry.name)
      continue
    }
    if (entry.expected === null) throw new Error("Invalid edit admitted: " + entry.name)
    const expected = prefix + entry.expected
    const view = new EditorView({
      state: EditorState.create({ doc, extensions: [lineNumbers(), history()] }),
      parent: document.querySelector("main")!,
    })
    try {
      await new Promise(requestAnimationFrame)
      if (entry.prefixLines) {
        const drawn = view.dom.querySelectorAll(".cm-line").length
        if (drawn < 1 || drawn >= entry.prefixLines) throw new Error("Expected windowed rendering")
        lines.push("CodeMirror mounted lines before edit: " + drawn)
      }
      const check = (stage: string, expectedText: string) => {
        if (view.state.doc.toString().replaceAll("\n", eol) !== expectedText) {
          throw new Error(stage + " failed: " + entry.name)
        }
      }
      view.dispatch({ selection: { anchor: from, head: to } })
      view.dispatch(view.state.replaceSelection(entry.insert))
      check("edit", expected)
      if (view.state.selection.main.head !== from + entry.insert.length) throw new Error("Caret: " + entry.name)
      if (!undo(view)) throw new Error("Undo unavailable")
      check("undo", prefix + entry.source)
      if (!redo(view)) throw new Error("Redo unavailable")
      check("redo", expected)
      lines.push("PASS edit + caret + undo + redo " + entry.name)
    } finally {
      view.destroy()
    }
  }
  lines.push("CodeMirror: " + (suite.cases.length + review.cases.length) + " cases passed")
  return { ok: true, lines }
}

Object.assign(window, { probeResult: run().catch((error) => ({ ok: false, error: String(error) })) })
