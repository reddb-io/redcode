import { expect, test } from "bun:test"
import { delegationActivity, delegationReceipt, liveChildState } from "../src/delegation-activity.js"

test("a sibling's approval does not change the outcome of the completed child", () => {
  expect(liveChildState(true, true)).toBe("waiting")
  expect(liveChildState(false, false, "succeeded")).toBe("done")
  expect(liveChildState(false, false)).toBeUndefined()
})

test("an unknown launch result or unrelated receipt cannot confirm completion", () => {
  const launch = { action: "delegate", driver: "codex", task: "Review API" }
  expect(delegationActivity("external_delegate", launch, "completed", {}, "invalid")?.status).toBe("unknown")
  const delegation = { driver: "codex", taskID: "a", childID: "harness-A", status: "completed" }
  expect(delegationReceipt({ source: "external-delegation", taskID: "b", delegation }, "")).toBeUndefined()
  expect(delegationReceipt({ source: "subagent", childID: "a", state: "running" }, "")).toBeUndefined()
  expect(
    delegationActivity("redcode_delegate_task", { ...launch, requestID: "b" }, "completed", { delegation }),
  ).toBeUndefined()
  expect(
    delegationActivity("external_delegate", { action: "cancel", taskID: "b" }, "completed", { delegation }),
  ).toBeUndefined()
  expect(
    delegationActivity("redcode_delegate_task", { driver: "redcode", task: "Review" }, "completed", {
      delegation: { ...delegation, driver: "redcode", childID: "ses_a" },
    })?.sessionID,
  ).toBe("ses_a")
})
