import { createHash } from "node:crypto"
import { execFile } from "node:child_process"
import { access, writeFile } from "node:fs/promises"
import path from "node:path"
import { DatabaseSync } from "node:sqlite"
import { promisify } from "node:util"
import type { packagedFlow } from "./packaged-flow"

// Seed the same durable records read after restart. The renderer and its server use their normal APIs.
export async function seedTaskReview(fixture: Awaited<ReturnType<typeof packagedFlow>>) {
  const sessionID = "ses_packaged_review"
  const taskID = "todo_release_contract"
  const title = "Verify retry contract"
  const command = "node --test contract.test.cjs"
  const callID = "check-replacement-contract"
  const messageID = "msg_parent_acceptance"
  const cancelled = "attempt-original"
  const current = "attempt-replacement"
  const originalText = "Original child had only checked the request shape."
  const currentText = "Replacement verified the request and response."
  const lateText = "Late success received after cancellation."
  const explanation = "The replacement satisfies the response contract."
  await fixture.request("/api/session", {
    id: sessionID,
    title: "Packaged retry review",
    location: { directory: fixture.directory },
  })
  await writeFile(
    path.join(fixture.directory, "response.json"),
    JSON.stringify({ attempt: current, status: "verified" }),
  )
  await writeFile(
    path.join(fixture.directory, "contract.test.cjs"),
    [
      "const assert = require('node:assert/strict')",
      "require('node:test')('replacement response contract', () => {",
      "  assert.deepEqual(require('./response.json'), {attempt:'attempt-replacement', status:'verified'})",
      "})",
    ].join("\n"),
  )
  const time = Date.now()
  const { stdout } = await promisify(execFile)(process.execPath, ["--test", "contract.test.cjs"], {
    cwd: fixture.directory,
  })
  const state = {
    status: "completed",
    input: { command },
    content: [{ type: "text", text: stdout }],
    metadata: { exit: 0 },
  }
  const digest = (value: string) => createHash("sha256").update(value).digest("hex")
  const evidence = {
    tool: "shell",
    callID,
    messageID,
    explanation,
    hash: digest(JSON.stringify(state)),
    observed: time + 3,
  }
  await Promise.all([access(fixture.sessionDatabase), access(fixture.harnessDatabase)])
  const sessions = new DatabaseSync(fixture.sessionDatabase)
  const harness = new DatabaseSync(fixture.harnessDatabase)
  try {
    sessions.exec("PRAGMA busy_timeout=5000; BEGIN IMMEDIATE")
    harness.exec("PRAGMA busy_timeout=5000; BEGIN IMMEDIATE")
    const latest = sessions
      .prepare("SELECT COALESCE(MAX(seq), 0) AS seq FROM session_message WHERE session_id=?")
      .get(sessionID)
    const firstSeq = Number(latest?.seq ?? 0) + 1
    const message = sessions.prepare(
      "INSERT INTO session_message(id,session_id,type,seq,time_created,time_updated,data) VALUES(?,?,?,?,?,?,?)",
    )
    const event = harness.prepare("INSERT INTO event(run,kind,text) VALUES(?, 'text', ?)")
    for (const [seq, requestID] of [cancelled, current].entries()) {
      const original = requestID === cancelled
      const childID = "run-" + requestID
      const status = original ? "interrupted" : "completed"
      const driver = original ? "codex" : "claude"
      const text = original ? originalText : currentText
      const cursor = event.run(childID, text).lastInsertRowid
      harness
        .prepare(
          "INSERT INTO harness_delegation(id,parent,child,driver,phase,finished_cursor,cancelled_at,notified) VALUES(?,?,?,?,?,?,?,1)",
        )
        .run(requestID, "session:" + sessionID, childID, driver, status, cursor, original ? time : null)
      if (original) event.run(childID, lateText)
      const snapshot = { taskID: requestID, driver, childID, status }
      const receipt = { ...snapshot, ...(original ? { cancelledAt: time } : {}), events: [{ kind: "text", text }] }
      message.run(
        "msg_external_" + digest(requestID),
        sessionID,
        "synthetic",
        firstSeq + seq,
        time,
        time,
        JSON.stringify({
          time: { created: time + seq },
          metadata: { source: "external-delegation", taskID: requestID, delegation: snapshot },
          text: "<delegated_task_result>" + JSON.stringify(receipt) + "</delegated_task_result>",
        }),
      )
    }
    message.run(
      messageID,
      sessionID,
      "assistant",
      firstSeq + 2,
      time + 2,
      time + 3,
      JSON.stringify({
        agent: "build",
        model: { providerID: "fixture", id: "fixture" },
        finish: "stop",
        time: { created: time + 2, completed: time + 3 },
        content: [
          {
            type: "tool",
            id: callID,
            name: "shell",
            executed: true,
            time: { created: time + 2, completed: time + 3 },
            state,
          },
        ],
      }),
    )
    const base = { id: taskID, content: title, priority: "high" }
    const externalInputs = { requestIDs: [current], command }
    sessions
      .prepare("INSERT INTO todo_history(session_id,task_id,revision,data,created) VALUES(?,?,1,?,?)")
      .run(
        sessionID,
        taskID,
        JSON.stringify({
          ...base,
          status: "in_progress",
          revision: 1,
          externalInputs: { requestIDs: [cancelled], command },
        }),
        time,
      )
    sessions
      .prepare(
        "INSERT INTO todo(session_id,position,task_id,revision,content,status,priority,details,time_created,time_updated) VALUES(?,0,?,2,?,'completed','high',?,?,?)",
      )
      .run(sessionID, taskID, title, JSON.stringify({ externalInputs, evidence }), time, time + 3)
    harness.exec("COMMIT")
    sessions.exec("COMMIT")
  } finally {
    harness.close()
    sessions.close()
  }
  return {
    sessionID,
    taskID,
    title,
    command,
    callID,
    messageID,
    cancelled,
    current,
    originalText,
    currentText,
    lateText,
    explanation,
  }
}
