import { expect, test } from "bun:test"
import { Database } from "bun:sqlite"
import { createRunOverview, runForest } from "../src/harness-overview"
import type { Harness } from "@opencode/schema/harness"

const idle = { state: "ready", queued: 0, requests: 0, activeTasks: 0, waitingOnTask: false } as const

test("the command center prioritizes waiting families and counts work below a ready coordinator", () => {
  const rows = runForest([
    { ...idle, id: "other" },
    { ...idle, id: "worker", parent: "coordinator", state: "waiting", requests: 2, decision: "permission" },
    { ...idle, id: "independent", state: "running" },
    { ...idle, id: "coordinator", parent: "parent" },
    { ...idle, id: "parent", parent: "session:local" },
    { ...idle, id: "second", parent: "parent", activeTasks: 2, waitingOnTask: true, requests: 1, decision: "question" },
  ])
  expect(rows.map((row) => row.runID)).toEqual(["parent", "coordinator", "worker", "second", "independent", "other"])
  expect(rows[0]).toMatchObject({ parentSessionID: "local", depth: 0, activeDescendants: 2, working: false })
  expect(rows[1]).toMatchObject({ parentRunID: "parent", depth: 1, activeDescendants: 1 })
  expect(rows[2]).toMatchObject({ parentRunID: "coordinator", depth: 2, requests: 2 })
  expect(rows[0]?.descendantDecision).toBe("permission")
  expect(rows[1]?.descendantDecision).toBe("permission")
  expect(rows[0]?.decision).toBeUndefined()
  expect(rows[3]?.waitingOnTask).toBeTrue()
})

test("missing parents and cycles keep each run reachable once", () => {
  const rows = runForest([
    { ...idle, id: "a", parent: "b" },
    { ...idle, id: "b", parent: "a" },
    { ...idle, id: "orphan", parent: "gone" },
  ])
  expect(rows.map((r) => [r.runID, r.depth])).toEqual([
    ["orphan", 0],
    ["a", 0],
    ["b", 1],
  ])
})

test("list data excludes task output and counts only queued prompts and awaited work", () => {
  using db = new Database(":memory:")
  db.exec(
    "CREATE TABLE prompt(run TEXT,status TEXT); CREATE TABLE native_task(run TEXT,data TEXT); CREATE TABLE harness_delegation(child TEXT,parent TEXT,driver TEXT)",
  )
  const overview = createRunOverview(db)
  db.exec("INSERT INTO prompt VALUES('a','queued'),('a','admitted'),('b','cancelled')")
  const add = db.query("INSERT INTO native_task VALUES(?,?)")
  for (const [run, kind, status, wait] of [
    ["a", "command", "running", false],
    ["a", "agent", "succeeded", false],
    ["b", "agent", "running", false],
    ["c", "command", "running", true],
  ]) {
    add.run(
      String(run),
      JSON.stringify({ kind, status, output: "private output", wait: wait ? { state: "waiting" } : undefined }),
    )
  }
  const runs = ["a", "b", "c"].map((id) => ({ id, state: "ready" })) as Harness.Run[]
  const result = overview(runs, (id) => (id === "a" ? [{ kind: "question" }] : []))
  expect(result.activity[0]?.decision).toBe("question")
  expect(result.activity[0]?.waitingOnTask).toBeUndefined()
  expect(result.activity[2]?.waitingOnTask).toBeTrue()
  expect(result.runs.map((r) => r.queued)).toEqual([1, 0, 0])
  expect(result.activity.map((r) => [r.runID, r.activeTasks, r.working, r.requests])).toEqual([
    ["a", 1, false, 1],
    ["b", 1, true, 0],
    ["c", 1, true, 0],
  ])
  expect(JSON.stringify(result)).not.toContain("private output")
})
