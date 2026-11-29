// Isolate message projection writes. Both layouts receive the same completed parts and stream updates.
import { Database } from "bun:sqlite"
import { mkdtempSync, rmdirSync, rmSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"

type Part = { type: "text" | "tool"; content: string }

const parts = 24
const updatesPerPart = 16
const chunk = "0123456789abcdef".repeat(48)

function benchmark(layout: "message" | "part") {
  const directory = mkdtempSync(join(tmpdir(), "redcode-session-part-"))
  const filename = join(directory, "sample.sqlite")
  try {
    using db = new Database(filename)
    db.exec(`
      PRAGMA journal_mode = WAL;
      PRAGMA synchronous = NORMAL;
      PRAGMA cache_size = -8000;
      PRAGMA wal_autocheckpoint = 0;
      CREATE TABLE message (id TEXT PRIMARY KEY, data TEXT NOT NULL);
      INSERT INTO message VALUES ('message', '{"content":[]}');
      CREATE TABLE part (
        message_id TEXT NOT NULL REFERENCES message (id),
        position INTEGER NOT NULL,
        data TEXT NOT NULL,
        PRIMARY KEY (message_id, position)
      );
    `)
    db.exec("PRAGMA wal_checkpoint(TRUNCATE);")
    const readMessage = db.query<{ data: string }, []>("SELECT data FROM message WHERE id = 'message'")
    const writeMessage = db.query("UPDATE message SET data = ? WHERE id = 'message'")
    const readPart = db.query<{ data: string }, [number]>(
      "SELECT data FROM part WHERE message_id = 'message' AND position = ?",
    )
    const writePart = db.query(`
      INSERT INTO part VALUES ('message', ?, ?)
      ON CONFLICT (message_id, position) DO UPDATE SET data = excluded.data
    `)
    Bun.gc(true)
    const rss = process.memoryUsage.rss()
    let peakRss = rss
    const cpu = process.cpuUsage()
    const started = performance.now()
    for (let position = 0; position < parts; position++) {
      const type = position % 3 === 2 ? "tool" : "text"
      for (let update = 0; update < updatesPerPart; update++) {
        if (layout === "message") {
          const message: { content: Part[] } = JSON.parse(readMessage.get()!.data)
          message.content[position] = { type, content: (message.content[position]?.content ?? "") + chunk }
          writeMessage.run(JSON.stringify(message))
        } else {
          const row = readPart.get(position)
          const existing: Part | undefined = row ? JSON.parse(row.data) : undefined
          writePart.run(position, JSON.stringify({ type, content: (existing?.content ?? "") + chunk }))
        }
      }
      peakRss = Math.max(peakRss, process.memoryUsage.rss())
    }
    const elapsedMs = performance.now() - started
    const usage = process.cpuUsage(cpu)
    // Disabling auto-checkpoints makes the on-disk WAL measure bytes generated, not the steady-state file size.
    const walBytes = Bun.file(`${filename}-wal`).size
    const content: Part[] =
      layout === "message"
        ? JSON.parse(readMessage.get()!.data).content
        : db
            .query<{ data: string }, []>("SELECT data FROM part WHERE message_id = 'message' ORDER BY position")
            .all()
            .map((row) => JSON.parse(row.data))
    return {
      layout,
      elapsedMs,
      cpuMs: (usage.user + usage.system) / 1000,
      walBytes,
      observedRssGrowthBytes: peakRss - rss,
      hash: new Bun.CryptoHasher("sha256").update(JSON.stringify(content)).digest("hex"),
    }
  } finally {
    rmSync(filename, { force: true })
    rmdirSync(directory)
  }
}

const layout = process.argv[2]
if (layout !== "message" && layout !== "part") throw new Error("Choose message or part to run in a fresh process")
console.log(JSON.stringify({ parts, updatesPerPart, ...benchmark(layout) }))
