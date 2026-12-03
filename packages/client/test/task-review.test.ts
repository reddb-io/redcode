import { expect, test } from "bun:test"
import { readTaskAnswer, taskReview, type OpenCodeClient, type TodoReconciliation } from "../src/promise"

const parent = "parent"
const messageID = "receipt"
const requestID = "retry"
const payload = {
  driver: "claude",
  childID: "child",
  taskID: requestID,
  status: "completed",
  events: [
    { kind: "text", text: "Beginning. " },
    { kind: "text", text: "Last sentence." },
  ],
}
const client = (archive: () => unknown) =>
  ({
    harness: { delegationResponse: archive },
    session: {
      message: {
        get: async ({ sessionID, messageID: id }: { sessionID: string; messageID: string }) => {
          expect([sessionID, id]).toEqual([parent, messageID])
          return {
            id,
            type: "synthetic",
            metadata: { source: "external-delegation", taskID: requestID },
            text: "<delegated_task_result>" + JSON.stringify(payload) + "</delegated_task_result>",
          }
        },
      },
    },
  }) as unknown as OpenCodeClient

test("an older server opens the exact delivered message without querying a harness archive", async () => {
  const report = {
    sessionID: parent,
    task: { id: "t" },
    inputs: [],
    external: { reports: [{ requestID, childID: "child", messageID, status: "completed" }] },
  } as TodoReconciliation
  const [row] = taskReview(report)
  const answer = await readTaskAnswer(
    client(() => {
      throw new Error("unexpected archive request")
    }),
    row!.answer!,
    new AbortController().signal,
  )
  expect(answer).toEqual({ source: "delivery", text: "Beginning. Last sentence." })
})

test("a session reader may open its receipt when the host archive requires administration", async () => {
  const api = client(() => {
    throw Object.assign(new Error("Host access denied"), { name: "ConsoleForbiddenError" })
  })
  const ref = { sessionID: parent, messageID, requestID, archive: true }
  expect((await readTaskAnswer(api, ref, new AbortController().signal)).source).toBe("delivery")
  await expect(readTaskAnswer(api, { ...ref, requestID: "other" }, new AbortController().signal)).rejects.toThrow(
    "Invalid delivery",
  )
})
