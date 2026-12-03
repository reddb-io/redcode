import { expect, test } from "bun:test"
import { delegationLabel } from "../src/delegation-label.js"

test("names the requested executor and keeps a long brief on one compact line", () => {
  expect(delegationLabel("external_delegate", { action: "delegate", driver: "claude", task: "Check\n logs" })).toBe(
    "Claude · Check logs",
  )
  expect(delegationLabel("mcp__redcode__redcode_delegate_task", { driver: "codex" })).toBe("Codex")
  expect(delegationLabel("redcode/redcode_delegate_task", { driver: "claude" })).toBe("Claude")
  expect(delegationLabel("redcode_delegate_task", { driver: "redcode", task: "x".repeat(81) })).toBe(
    "Redcode · " + "x".repeat(79) + "…",
  )
})

test("does not infer a launch from a status call, an unsupported route or an unrelated tool", () => {
  expect(delegationLabel("external_delegate", { action: "status", driver: "claude" })).toBeUndefined()
  expect(delegationLabel("external_delegate", { action: "delegate", driver: "redcode" })).toBeUndefined()
  expect(delegationLabel("another_delegate_task", { driver: "codex" })).toBeUndefined()
})
