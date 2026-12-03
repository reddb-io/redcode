import { expect, test } from "bun:test"
import { createHash } from "node:crypto"
import { mkdtemp, rm, writeFile } from "node:fs/promises"
import os from "node:os"
import path from "node:path"
import { Schema } from "effect"
import { Session } from "@opencode/schema/session"
import { SessionMessage } from "@opencode/schema/session-message"
import { SessionTodo } from "@opencode/schema/session-todo"
import { differingFindings, type ReportedFindings } from "@opencode/schema/delegation-answer"
import { SessionTaskExternal } from "../src/session/task-external"
import type { SessionTaskFacts } from "../src/session/task-facts"

const sessionID = Session.ID.make("ses_parent")
const command = "bun joint.js"
const task: SessionTodo.Info = {
  id: "todo_integrate",
  content: "Render API data on desktop",
  priority: "high",
  status: "in_progress",
  externalInputs: { requestIDs: ["api", "desktop"], command },
}

function receipt(id: string, driver: "codex" | "claude", text: string, created: number, status = "completed") {
  const data = { taskID: id, driver, status, childID: driver + "-run" }
  return Schema.decodeUnknownSync(SessionMessage.Synthetic)({
    id: "msg_external_" + createHash("sha256").update(id).digest("hex"),
    time: { created },
    type: "synthetic",
    metadata: { source: "external-delegation", taskID: id, delegation: data },
    text:
      "<delegated_task_result>\n" +
      JSON.stringify({ ...data, events: [{ kind: "text", text }] }) +
      "\n</delegated_task_result>",
  })
}

function check(name: string, cmd: string, exit: number, output: string, started: number): SessionTaskFacts.Result {
  return {
    sessionID,
    messageID: "msg_" + name,
    callID: name,
    tool: "shell",
    started,
    completed: started + 1,
    successful: exit === 0,
    settled: true,
    errored: false,
    abandoned: false,
    kind: "verification",
    exit,
    paths: [],
    hash: name,
    error: "",
    input: { command: cmd },
    summary: JSON.stringify({ output: [{ type: "text", text: output }] }),
  }
}

test("two isolated passes do not accept an incompatible API and desktop contract", async () => {
  const directory = await mkdtemp(path.join(os.tmpdir(), "redcode-contract-"))
  const api = receipt("api", "codex", "API unit passed. Returns display_name.", 10)
  const desktop = receipt("desktop", "claude", "Desktop unit passed. Reads displayName.", 20)
  const results: SessionTaskFacts.Result[] = []
  const observed = { directory, sessionID, results, deliveries: SessionTaskExternal.receipts([desktop, api]) }
  const execute = async (file: string, name: string, time: number) => {
    const child = Bun.spawn([process.execPath, file], { cwd: directory, stdout: "pipe", stderr: "pipe" })
    const [stdout, stderr, exit] = await Promise.all([
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
      child.exited,
    ])
    results.push(check(name, "bun " + file, exit, stdout + stderr, time))
    return exit
  }
  try {
    await writeFile(path.join(directory, "api.cjs"), 'module.exports = () => ({display_name:"Ada"})')
    await writeFile(path.join(directory, "desktop.cjs"), "module.exports = row => row.displayName")
    await writeFile(
      path.join(directory, "api.js"),
      'require("node:assert/strict").equal(require("./api.cjs")().display_name, "Ada")',
    )
    await writeFile(
      path.join(directory, "desktop.js"),
      'require("node:assert/strict").equal(require("./desktop.cjs")({displayName:"Ada"}), "Ada")',
    )
    await writeFile(
      path.join(directory, "joint.js"),
      'const row = require("./api.cjs")(); if (require("./desktop.cjs")(row) !== "Ada") { console.error("Expected displayName, received " + Object.keys(row)); process.exit(1) }',
    )
    expect(await execute("api.js", "api-unit", 25)).toBe(0)
    expect(await execute("desktop.js", "desktop-unit", 30)).toBe(0)
    expect(SessionTaskExternal.completionError(task, observed)).toContain("declared integration command")
    expect(await execute("joint.js", "joint-fail", 40)).toBe(1)
    const report = SessionTaskExternal.inspect(task, observed)
    expect(report?.reports.map((r) => [r.driver, r.childID, r.excerpt])).toEqual([
      ["codex", "codex-run", "API unit passed. Returns display_name."],
      ["claude", "claude-run", "Desktop unit passed. Reads displayName."],
    ])
    expect(report?.check).toMatchObject({
      passed: false,
      callID: "joint-fail",
      excerpt: "Expected displayName, received display_name\n",
    })
    expect(SessionTaskExternal.completionError(task, observed)).toContain("joint-fail")
    await writeFile(path.join(directory, "desktop.cjs"), "module.exports = row => row.display_name")
    expect(await execute("joint.js", "joint-pass", 50)).toBe(0)
    expect(SessionTaskExternal.inspect(task, observed, [])?.previousFailure).toMatchObject({
      exit: 1, callID: "joint-fail", excerpt: "Expected displayName, received display_name\n",
    })
    expect(SessionTaskExternal.completionError(task, observed)).toContain("must cite")
    const accepted = {
      ...task,
      evidence: {
        callID: "joint-pass",
        messageID: "msg_joint-pass",
        explanation: "Integrated API renders Ada",
        tool: "shell",
        hash: "joint-pass",
        observed: 51,
      },
    }
    expect(SessionTaskExternal.completionError(accepted, observed)).toBeUndefined()
    results.push(check("regressed", command, 1, "regression", 60))
    expect(SessionTaskExternal.completionError(accepted, observed)).toContain("regressed")
  } finally {
    await rm(directory, { recursive: true, force: true })
  }
}, 30_000)

test("only current children reporting different values for the same subject are compared", () => {
  const messages = [
    receipt("api", "codex", "Finding[response field] = display_name\nFinding[format] = json", 10),
    receipt("desktop", "claude", "Finding[response field] = displayName\nFinding[format] = json", 12),
    receipt("old", "codex", "Finding[format] = csv", 20, "interrupted"),
  ]
  const observed = { sessionID, results: [], deliveries: SessionTaskExternal.receipts(messages) }
  const answers: ReportedFindings[] = []
  const report = SessionTaskExternal.inspect(task, observed, ["api", "old"], answers)
  expect(report?.previousReports).toMatchObject([{ requestID: "old", status: "interrupted" }])
  expect(differingFindings(answers)).toEqual([{ subject: "response field", observations: [
    { requestID: "api", value: "display_name" }, { requestID: "desktop", value: "displayName" },
  ] }])
})

test("missing, empty, interrupted and late deliveries cannot approve the parent", () => {
  const api = receipt("api", "codex", "delivered", 12)
  const desktop = receipt("desktop", "claude", "done", 30)
  const early = check("early", command, 0, "ok", 15)
  early.completed = 40
  const other = { ...check("other", command, 0, "ok", 50), sessionID: Session.ID.make("ses_other") }
  const wrongDirectory = { ...check("outside", command, 0, "ok", 55), input: { command, workdir: "other" } }
  const inBackground = { ...check("background", command, 0, "ok", 60), input: { command, background: true } }
  const inspect = (...messages: SessionMessage.Info[]) =>
    SessionTaskExternal.inspect(task, {
      sessionID,
      directory: process.cwd(),
      results: [early, other, wrongDirectory, inBackground],
      deliveries: SessionTaskExternal.receipts(messages),
    })
  expect(inspect(api)?.reports[1]?.status).toBe("pending")
  expect(inspect(api, { ...desktop, id: api.id })?.reports[1]?.status).toBe("pending")
  expect(inspect(api, receipt("desktop", "claude", " ", 30))?.reports[1]?.status).toBe("empty")
  expect(inspect(api, receipt("desktop", "claude", "stopped", 30, "interrupted"))?.reports[1]?.status).toBe(
    "interrupted",
  )
  expect(inspect(api, desktop)?.check).toBeUndefined()
})
