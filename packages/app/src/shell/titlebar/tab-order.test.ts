import { expect, test } from "bun:test"
import { adjacentTabKey, indexVisibleTabs, mergeVisibleTabOrder } from "./tab-order"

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
