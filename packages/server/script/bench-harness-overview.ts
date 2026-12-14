// Run from packages/server with bun script/bench-harness-overview.ts
// Measures list enrichment and ordering, excluding provider discovery, HTTP and painting.
import { Database } from "bun:sqlite"
import { deepStrictEqual } from "node:assert"
import type { Harness } from "@opencode/schema/harness"
import { AbsolutePath } from "@opencode/schema/schema"
import { createRunOverview } from "../src/harness-overview"

using db = new Database(":memory:")
db.exec(`
  CREATE TABLE prompt (id TEXT PRIMARY KEY, run TEXT NOT NULL, text TEXT NOT NULL, status TEXT NOT NULL, images TEXT);
  CREATE TABLE native_task (run TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY(run,id));
  CREATE TABLE harness_delegation (child TEXT PRIMARY KEY, parent TEXT NOT NULL, driver TEXT NOT NULL);
`)
const records: Harness.Run[] = Array.from({ length: 500 }, (_, i) => ({
  id: "agent-" + i,
  driver: "codex",
  directory: AbsolutePath.make(process.cwd()),
  state: i % 10 ? "ready" : "running",
  createdAt: "2026-12-13T00:00:00Z",
  capabilities: { interrupt: true, resume: true, steer: true },
  queued: 0,
}))
const insert = db.query("INSERT INTO prompt VALUES(?,?,'example',?,NULL)")
const task = db.query("INSERT INTO native_task VALUES(?,'worker',?)")
const child = db.query("INSERT INTO harness_delegation VALUES(?,?,'codex')")
for (const [i, run] of records.entries()) {
  for (let j = 0; j < 10; j++) insert.run(`${i}-${j}`, run.id, i % 10 === 0 && j === 9 ? "queued" : "sent")
  task.run(run.id, JSON.stringify({ kind: "agent", status: i % 20 ? "succeeded" : "running" }))
  if (i % 5) child.run(run.id, records[i - (i % 5)].id)
}
function previous() {
  return records.map((run) => ({
    ...run,
    queued: db
      .query<{ count: number }, [string]>("SELECT count(*) AS count FROM prompt WHERE run=? AND status='queued'")
      .get(run.id)!.count,
  }))
}
function medianMs(fn: () => unknown) {
  for (let i = 0; i < 3; i++) fn()
  const samples = Array.from({ length: 15 }, () => {
    const start = performance.now()
    fn()
    return performance.now() - start
  })
  return Number(samples.sort((a, b) => a - b)[7].toFixed(3))
}
const oldMs = medianMs(previous)
const expected = previous()
const overview = createRunOverview(db)
const current = () => overview(records, () => 0)
deepStrictEqual(current().runs, expected)
console.log({ oldMs, indexedOldMs: medianMs(previous), overviewMs: medianMs(current) })
