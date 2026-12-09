import { expect, test } from "bun:test"
import { readOnlyBridge, sandboxDocument } from "./mcp-app-bridge"

test("an app gets the retained tool response exactly once after handshake and cannot call host tools", () => {
  const messages: object[] = []
  const receive = readOnlyBridge({ filter: "open" }, "Three matches", { count: 3 }, (m) => messages.push(m))
  const ready = { jsonrpc: "2.0", method: "ui/notifications/initialized" }
  receive(ready)
  expect(messages).toBeEmpty()
  receive({ jsonrpc: "2.0", method: "ui/initialize", id: 1 })
  receive(ready)
  receive(ready)
  receive({ jsonrpc: "2.0", method: "tools/call", id: 2 })
  expect(messages).toMatchObject([
    { id: 1, result: { hostCapabilities: { sandbox: {} } } },
    { method: "ui/notifications/tool-input", params: { arguments: { filter: "open" } } },
    { method: "ui/notifications/tool-result", params: { structuredContent: { count: 3 } } },
    { id: 2, error: { code: -32601 } },
  ])
})

test("the host network policy precedes the resource markup", () => {
  const doc = sandboxDocument("<p>hello</p>")
  expect(doc.indexOf("Content-Security-Policy")).toBeLessThan(doc.indexOf("<p>"))
  expect(doc).toContain("connect-src 'none'")
})

test("clamps ui/notifications/size-changed heights within safe inline bounds", () => {
  const heights: number[] = []
  const receive = readOnlyBridge({}, "", undefined, () => {}, (height) => heights.push(height))
  receive({ jsonrpc: "2.0", method: "ui/notifications/size-changed", params: { height: 40 } })
  receive({ jsonrpc: "2.0", method: "ui/notifications/size-changed", params: { height: 480 } })
  receive({ jsonrpc: "2.0", method: "ui/notifications/size-changed", params: { height: 5000 } })
  expect(heights).toEqual([120, 480, 900])
})
