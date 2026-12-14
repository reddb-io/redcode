import { expect, test } from "bun:test"
import suite from "./source.cases.json"
import { inverseEdit, recoverable, sourceDocument, sourcePath, sourceText } from "./source"

for (const entry of suite) {
  test(entry.name, () => {
    const selection = entry.selection && { start: entry.selection[0], end: entry.selection[1] }
    const text = sourceText(new TextEncoder().encode(entry.text))

    if (text === undefined) throw new Error("Unexpected rejection")
    const document = sourceDocument(text, entry.patch, selection)

    expect(document.changes.map((line) => [line.start, line.end])).toEqual(entry.ranges)
    expect(document.index).toBe(entry.index)
    if (entry.reverted !== undefined) {
      const edit = inverseEdit(text, document.changes[document.index])
      expect(edit ? text.slice(0, edit.from) + edit.insert + text.slice(edit.to) : text).toBe(entry.reverted)
    }
  })
}

test("Only a worktree-relative path can be opened", () => {
  expect(sourcePath("./src\\a # %25.ts")).toBe("src/a # %25.ts")
  for (const file of ["", "C:\\a", "../a", "src/./a", "src/../a", "/abs", "a//b", "a\0b", "skill://a"]) {
    expect(sourcePath(file)).toBeUndefined()
  }
})

test("Removed lines never map to a matching current line", () => {
  for (const side of [{ side: "deletions" }, { endSide: "deletions" }] as const) {
    expect(sourceDocument("same\n", "@@ -1 +1 @@\n-same\n+same", { start: 1, end: 1, ...side }).changes).toEqual([])
  }
})

test("Local recovery accepts exact originals and only safe, normalized drafts", () => {
  const original = "\uFEFFline\r\n"
  const text = "line 🧪\n"
  expect(recoverable({ original, text })).toBe(true)
  expect(recoverable({ original, text: "" })).toBe(true)
  expect(recoverable({ original: "one\r\ntwo\n", text })).toBe(false)
  expect(recoverable({ original, text: "two\r\n" })).toBe(false)
  for (const invalid of [
    "\0",
    "\uD800",
    "🚀".repeat(524289),
    "-----BEGIN PRIVATE KEY-----\nvalue\n-----END PRIVATE KEY-----",
  ]) {
    expect(recoverable({ original, text: invalid })).toBe(false)
    expect(recoverable({ original: invalid, text })).toBe(false)
  }
})

test("Reject binary, invalid UTF-8, secret and oversized sources", () => {
  expect(sourceText(new Uint8Array([0]))).toBeUndefined()
  expect(() => sourceText(new Uint8Array([255]))).toThrow()
  expect(sourceText(new TextEncoder().encode("a\rb"))).toBeUndefined()
  expect(sourceText(new Uint8Array(2 * 1024 * 1024 + 1).fill(97))).toBeUndefined()
  expect(
    sourceText(new TextEncoder().encode("-----BEGIN PRIVATE KEY-----\nvalue\n-----END PRIVATE KEY-----")),
  ).toBeUndefined()
})
