import { expect, test } from "bun:test"
import { adjacentTabKey, createRecentTabs, indexVisibleTabs, mergeVisibleTabOrder } from "./tab-order"

test("recent tab previews skip hidden tabs, keep server identity and only commit the final visit", () => {
  const recent = createRecentTabs()
  const all = ["a/session", "hidden", "draft", "b/session"]
  for (const id of ["draft", "b/session", "hidden", "a/session"]) recent.visit(id, all)
  const visible = ["a/session", "draft", "b/session"]
  expect(recent.step("a/session", visible, 1)?.key).toBe("b/session")
  expect(recent.step("a/session", visible, 1)?.key).toBe("draft")
  recent.cancel()
  expect(recent.finish("a/session", visible)).toBeUndefined()
  expect(recent.step("a/session", visible, -1)?.key).toBe("draft")
  recent.step("a/session", visible, -1)
  expect(recent.finish("a/session", visible)).toBe("b/session")
  recent.visit("b/session", all)
  expect(recent.step("b/session", visible, 1)?.key).toBe("a/session")
  expect(recent.finish("b/session", ["draft", "b/session"])).toBeUndefined()
})

test("visible shortcut positions match keyboard navigation across a hidden tab and a draft", () => {
  const order = indexVisibleTabs(["c", "hidden", "draft", "a"], (key) => (key === "hidden" ? undefined : key))
  expect(order.keys).toEqual(["c", "draft", "a"])
  expect(order.positions.get("hidden")).toBeUndefined()
  expect(order.positions.get("draft")).toBe(1)
  expect(order.positions.get("a")).toBe(2)
  expect(adjacentTabKey(order.keys, "a", 1)).toBe("c")
  expect(adjacentTabKey(order.keys, "c", -1)).toBe("a")
})

test("merges reordered visible tabs around hidden tabs", () => {
  expect(mergeVisibleTabOrder(["a", "hidden", "b", "c"], ["a", "b", "c"], ["c", "a", "b"])).toEqual([
    "c",
    "hidden",
    "a",
    "b",
  ])
})
