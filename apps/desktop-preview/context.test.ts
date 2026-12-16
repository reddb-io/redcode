import { expect, test } from "bun:test"
import { contextLimit, contextText, noteCapacity, sourceLabel } from "./context"

test("page context keeps every line quoted and omits the query and fragment", () => {
  expect(contextText("https://example.com/path?ticket=secret#id", ["first\r\n\nsecond", "third"], " my note ")).toBe(
    "https://example.com/path\n\n> first\n> \n> second\n\n> third\n\nmy note",
  )
  expect(sourceLabel("about:blank")).toBe("")
  expect(contextText("about:blank", [], "Draft")).toBe("Draft")
})

test("the draft budget counts Markdown prefixes and line breaks", () => {
  const quotes = ["a\nb", "c"]
  const capacity = noteCapacity(quotes)
  expect(contextText("", quotes, "a".repeat(capacity))).toHaveLength(contextLimit)
  expect(noteCapacity(["x\n".repeat(1024)])).toBeLessThan(0)
  expect(noteCapacity([])).toBe(contextLimit)
})
