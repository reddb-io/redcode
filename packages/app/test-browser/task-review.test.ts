import { expect, test } from "bun:test"
import { act, createElement } from "react"
import { createRoot } from "react-dom/client"
import { taskReview, type TodoReconciliation, type AnswerPage } from "@opencode/client"
import { dict } from "../src/runtime/i18n/en"
import type { SharedLanguage } from "../src/runtime/react/language"
import { TaskReview } from "../src/shell/navigation/task-review.react"

test("the workbench opens only the selected attempt and distinguishes a passing check from acceptance", async () => {
  const report = {
    sessionID: "parent",
    task: { id: "join", externalInputs: { command: "bun test joint", requestIDs: ["retry", "other"] } },
    inputs: [],
    acceptance: "pending",
      disagreements: [
        {
          subject: "response field",
          observations: [
            { requestID: "retry", value: "id" },
            { requestID: "other", value: "name" },
          ],
        },
      ],
    external: {
      reports: [
        { requestID: "retry", childID: "codex-child", messageID: "reply-2", driver: "codex", status: "completed" },
      ],
      previousReports: [
        { requestID: "first", childID: "claude-child", messageID: "reply-1", status: "interrupted", cancelledAt: 42 },
      ],
      check: { callID: "check-1", messageID: "proof", exit: 0, passed: true },
    },
  } as TodoReconciliation
  const language = { t: (key: keyof typeof dict) => dict[key] } as SharedLanguage
  const host = document.createElement("div")
  document.body.append(host)
  const root = createRoot(host)
  const requests: string[] = []
  let deliver!: (page: AnswerPage) => void
  const rows = () => taskReview(report)
  const draw = () =>
    root.render(
      createElement(TaskReview, {
        language,
        rows: rows(),
        readAnswer: async (ref, signal) => {
          requests.push(ref.messageID)
          const page = await new Promise<AnswerPage>((resolve) => {
            deliver = resolve
          })
          expect(signal.aborted).toBe(false)
          return page
        },
      }),
    )
  const environment = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean }
  const prior = environment.IS_REACT_ACT_ENVIRONMENT
  environment.IS_REACT_ACT_ENVIRONMENT = true
  try {
    await act(draw)
    expect(host.textContent).toContain("Current attempts")
    expect(host.textContent).toContain("Superseded attempts")
    expect(host.textContent).toContain("Cancelled")
    expect(host.textContent).toContain("other → name")
    expect(host.textContent).toContain("Passed · awaiting acceptance")
    expect(requests).toEqual([])
    const open = [...host.querySelectorAll("article")]
      .find((item) => item.textContent.includes("Cancelled"))!
      .querySelector("button")!
    await act(() => open.click())
    expect(requests).toEqual(["reply-1"])
    await act(() => deliver({ source: "delivery", text: "Partial answer from the interrupted child" }))
    expect(host.textContent).toContain("Partial answer from the interrupted child")
    report.acceptance = "accepted"
    report.task.evidence = {
      callID: "check-1",
      messageID: "proof",
      tool: "shell",
      explanation: "Both results agree on the contract",
      hash: "abcd",
      observed: 1,
    }
    await act(draw)
    expect(host.textContent).toContain("Accepted")
    expect(host.textContent).toContain("Both results agree on the contract")
    expect(host.textContent).not.toContain("Passed · awaiting acceptance")
  } finally {
    await act(() => root.unmount())
    host.remove()
    environment.IS_REACT_ACT_ENVIRONMENT = prior
  }
})
