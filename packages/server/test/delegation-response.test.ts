import { expect, test } from "bun:test"
import { Database } from "bun:sqlite"
import { createHarnessDelegation } from "../src/harness-delegation"

test("read a frozen child result page by page across Unicode, event boundaries and database upgrades", () => {
  const db = new Database(":memory:")
  try {
    db.exec(`CREATE TABLE harness_delegation (id TEXT PRIMARY KEY, parent TEXT NOT NULL, child TEXT UNIQUE NOT NULL,
      driver TEXT NOT NULL, phase TEXT NOT NULL, error TEXT, finished_cursor INTEGER, notified INTEGER NOT NULL DEFAULT 0);
      CREATE TABLE event (cursor INTEGER PRIMARY KEY, run TEXT, kind TEXT, text TEXT)`)
    const insert = db.query("INSERT INTO event(run,kind,text) VALUES ('child',?,?)")
    const chunks = ["🚀".repeat(16_384), ...Array.from({ length: 19 }, (_, i) => "[" + i + "]")]
    for (const chunk of chunks) insert.run("text", chunk)
    insert.run("thinking", "private")
    db.query("INSERT INTO harness_delegation(id,child,parent,driver,phase,finished_cursor) VALUES (?,?,?,?,?,?)").run(
      "attempt",
      "child",
      "session:parent",
      "codex",
      "interrupted",
      chunks.length,
    )
    insert.run("text", "late answer")
    const api = createHarnessDelegation(db, {} as Parameters<typeof createHarnessDelegation>[1])
    expect(api.response("session:other", "attempt")).toBeNull()
    expect(() => api.response("session:parent", "attempt", "-1.2")).toThrow("cursor")
    let cursor: string | undefined
    let text = ""
    let pages = 0
    do {
      const page = api.response("session:parent", "attempt", cursor)!
      expect([...page.text].length).toBeLessThanOrEqual(8192)
      expect(++pages).toBeLessThan(20)
      text += page.text
      cursor = page.next
    } while (cursor)
    expect(pages).toBeGreaterThan(3)
    expect(text).toBe(chunks.join(""))
  } finally {
    db.close()
  }
})
