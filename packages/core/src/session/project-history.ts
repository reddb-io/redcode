import { Redact } from "@opencode/util/redact"
import { sql } from "drizzle-orm"
import { Effect } from "effect"
import type { Database } from "../database/database.js"
import { Project } from "../project.js"
import type { SessionMessage } from "./message.js"
import type { SessionSchema } from "./schema.js"
import { SessionTable } from "./sql.js"

type DB = Database.Interface["db"]
export type ProjectHistoryScope = Pick<SessionSchema.Info, "id" | "projectID" | "location">
const indexExists = sql`SELECT 1 FROM sqlite_master WHERE name = 'session_history_index_state'`

const initialize = Effect.fnUntraced(function* (db: DB) {
  if ((yield* db.all(indexExists)).length) return
  yield* db.transaction(
    (tx) =>
      Effect.gen(function* () {
        if ((yield* tx.all(indexExists)).length) return
        yield* tx.run(`CREATE VIEW session_history_text AS
        SELECT m.rowid AS rowid, m.id, m.session_id, m.time_created, m.type,
               s.project_id, s.workspace_id, s.directory, s.title,
               CASE m.type WHEN 'user' THEN json_extract(m.data, '$.text')
               ELSE (SELECT group_concat(json_extract(part.value, '$.text'), char(10))
                     FROM json_each(m.data, '$.content') AS part
                     WHERE json_extract(part.value, '$.type') = 'text') END AS body
        FROM session_message m JOIN session_v2 s ON s.id = m.session_id
        WHERE (m.type = 'user' OR (m.type = 'assistant' AND json_extract(m.data, '$.time.completed') IS NOT NULL))
          AND NOT EXISTS (SELECT 1 FROM json_each(s.metadata, '$.restricted') AS restricted WHERE restricted.key = m.id)
          AND (json_extract(s.revert, '$.messageID') IS NULL OR m.seq < COALESCE(
            (SELECT r.seq FROM session_message r WHERE r.id = json_extract(s.revert, '$.messageID')), m.seq + 1
          ))`)
        // Contentless storage keeps only the index. The source view filters restricted and staged-revert messages.
        yield* tx.run("CREATE VIRTUAL TABLE session_history_index USING fts5(body, content='', contentless_delete=1)")
        yield* tx.run("INSERT INTO session_history_index(session_history_index, rank) VALUES ('secure-delete', 1)")
        yield* tx.run(
          "CREATE TABLE session_history_index_state (id INTEGER PRIMARY KEY CHECK (id = 1), cursor INTEGER, done INTEGER NOT NULL)",
        )
        yield* tx.run("INSERT INTO session_history_index_state VALUES (1, NULL, 0)")
        yield* tx.run(`CREATE TRIGGER session_history_insert AFTER INSERT ON session_message BEGIN
        INSERT INTO session_history_index(rowid, body) SELECT rowid, body FROM session_history_text WHERE rowid = new.rowid;
      END`)
        yield* tx.run(`CREATE TRIGGER session_history_delete AFTER DELETE ON session_message BEGIN
        DELETE FROM session_history_index WHERE rowid = old.rowid;
      END`)
        yield* tx.run(`CREATE TRIGGER session_history_update AFTER UPDATE OF data, type ON session_message
        WHEN old.type = 'user' OR new.type = 'user'
          OR json_extract(old.data, '$.time.completed') IS NOT NULL
          OR json_extract(new.data, '$.time.completed') IS NOT NULL BEGIN
        DELETE FROM session_history_index WHERE rowid = old.rowid;
        INSERT INTO session_history_index(rowid, body) SELECT rowid, body FROM session_history_text WHERE rowid = new.rowid;
      END`)
        yield* tx.run(`CREATE TRIGGER session_history_visibility AFTER UPDATE OF metadata, revert ON session_v2
        WHEN json_extract(old.metadata, '$.restricted') IS NOT json_extract(new.metadata, '$.restricted')
          OR old.revert IS NOT new.revert BEGIN
        DELETE FROM session_history_index WHERE rowid IN (SELECT rowid FROM session_message WHERE session_id = new.id);
        INSERT INTO session_history_index(rowid, body) SELECT rowid, body FROM session_history_text WHERE session_id = new.id;
      END`)
      }),
    { behavior: "immediate" },
  )
})

function backfill(db: DB) {
  return db.transaction(
    (tx) =>
      Effect.gen(function* () {
        const [state] = yield* tx.all<{ cursor: number | null; done: number }>(
          sql`SELECT cursor, done FROM session_history_index_state WHERE id = 1`,
        )
        if (state.done) return true
        const [page] = yield* tx.all<{ end: number | null; size: number }>(
          sql`SELECT max(rowid) AS end, count(*) AS size FROM
          (SELECT rowid FROM session_message WHERE rowid > ${state.cursor ?? 0} ORDER BY rowid LIMIT 200)`,
        )
        if (page.end !== null) {
          yield* tx.run(sql`INSERT OR REPLACE INTO session_history_index(rowid, body)
          SELECT rowid, body FROM session_history_text WHERE rowid > ${state.cursor ?? 0} AND rowid <= ${page.end}`)
        }
        const done = page.size < 200
        yield* tx.run(
          sql`UPDATE session_history_index_state SET cursor = ${page.end}, done = ${Number(done)} WHERE id = 1`,
        )
        return done
      }),
    { behavior: "immediate" },
  )
}

export const searchProjectHistory = Effect.fn("Session.searchProjectHistory")(function* (
  db: DB,
  session: ProjectHistoryScope,
  query: string,
  limit: number,
  before?: SessionMessage.ID,
) {
  const terms = [...new Set(query.match(/[\p{L}\p{N}_]+/gu) ?? [])].slice(0, 12)
  if (!terms.length) return { matches: [] }
  const needle = terms.map((term) => `"${term}"`).join(" AND ")
  yield* initialize(db)
  // Index older sessions in bounded transactions without holding up normal server startup.
  const [index] = yield* db.all<{ done: number }>(sql`SELECT done FROM session_history_index_state WHERE id = 1`)
  let ready = Boolean(index.done)
  for (let batch = 0; batch < 20 && !ready; batch++) {
    ready = yield* backfill(db)
    if (!ready) yield* Effect.yieldNow
  }
  if (!ready) return { matches: [], indexing: true as const }
  const scope = sql`h.session_id <> ${session.id}
    AND h.project_id = ${session.projectID}
    AND h.workspace_id IS ${session.location.workspaceID ?? null}
    AND ${
      session.projectID === Project.ID.global
        ? sql`h.directory = ${sql.param(session.location.directory, SessionTable.directory)}`
        : sql`1`
    }`
  const rows = yield* db.all<{
    sessionID: string
    messageID: SessionMessage.ID
    title: string | null
    type: "user" | "assistant"
    body: string
  }>(sql`SELECT h.session_id AS sessionID, h.id AS messageID, h.title, h.type, h.body
    FROM session_history_index i JOIN session_history_text h ON h.rowid = i.rowid
    WHERE session_history_index MATCH ${needle}
      AND ${scope}
      AND ${
        before
          ? sql`(h.time_created, h.id) < (SELECT h.time_created, h.id FROM session_history_text h WHERE h.id = ${before} AND ${scope})`
          : sql`1`
      }
    ORDER BY h.time_created DESC, h.id DESC LIMIT ${limit + 1}`)
  return {
    matches: rows.slice(0, limit).map(({ body, title, ...row }) => {
      const text = Redact.redact(body)
      const at = text.toLowerCase().indexOf(terms[0].toLowerCase())
      const start = Math.max(0, at - 100)
      return { ...row, title: title ? Redact.redact(title) : null, excerpt: text.slice(start, start + 300) }
    }),
    ...(rows.length > limit ? { nextBefore: rows[limit - 1].messageID } : {}),
  }
})
