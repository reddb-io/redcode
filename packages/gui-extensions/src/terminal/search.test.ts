import { expect, test } from "bun:test"
import { findInTerminal, nextHit } from "./search"

test("finds literal text in scrollback, skips missing rows and wraps in either direction", () => {
  const rows = ["[a] and [A]", undefined, "α.[a]"]
  const buffer = {
    length: rows.length,
    getLine(row: number) {
      const text = rows[row]
      return text ? { translateToString: () => text } : undefined
    },
  }
  expect(findInTerminal(buffer, "")).toEqual([])
  expect(findInTerminal(buffer, "[a]")).toEqual([
    { row: 0, start: 0, end: 3 },
    { row: 0, start: 8, end: 11 },
    { row: 2, start: 2, end: 5 },
  ])
  expect(nextHit(3, 2, 1)).toBe(0)
  expect(nextHit(3, 0, -1)).toBe(2)
  expect(nextHit(0, -1, 1)).toBe(-1)
})
