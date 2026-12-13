import { expect, test } from "bun:test"
import { partitionThreads } from "./thread-groups"

test("named groups preserve timeline order and leave ungrouped rows in their date buckets", () => {
  const rows = [" Today ", null, "Today", "  ", "__proto__", 2].map((name, index) => ({
    session: { metadata: { "redcode.threadGroup": name } }, index,
  }))
  const { named, rest } = partitionThreads(rows)
  expect(named.map((group) => [group.title, group.sessions.map((row) => row.index)])).toEqual([
    ["Today", [0, 2]],
    ["__proto__", [4]],
  ])
  expect(rest.map((row) => row.index)).toEqual([1, 3, 5])
  expect(named[0]!.id).not.toBe("today")
})
