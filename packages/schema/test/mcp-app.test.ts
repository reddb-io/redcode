import { expect, test } from "bun:test"
import { descriptor } from "../src/mcp-app.js"

test("only MCP UI resources are views and app-only tools stay hidden from the model", () => {
  expect(descriptor({ "ui/resourceUri": "ui://old/view" })).toEqual({ uri: "ui://old/view", model: true })
  expect(descriptor({ ui: { resourceUri: "https://example.com", visibility: ["app"] } })).toEqual({
    uri: undefined,
    model: false,
  })
  expect(descriptor({ ui: { resourceUri: "ui://test", visibility: ["model"] } }).model).toBe(true)
})
