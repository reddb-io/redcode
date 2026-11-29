import { expect } from "bun:test"
import { Database } from "@opencode/core/database/database"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { Project } from "@opencode/core/project"
import { AbsolutePath } from "@opencode/core/schema"
import { Session } from "@opencode/core/session"
import { SessionExecution } from "@opencode/core/session/execution"
import { SessionMessage } from "@opencode/core/session/message"
import { SessionMessageTable, SessionTable } from "@opencode/core/session/sql"
import { Workspace } from "@opencode/schema/workspace"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { eq, sql } from "drizzle-orm"
import { Effect } from "effect"
import { offlineModels } from "./fixture/models"
import { tmpdirScoped } from "./fixture/tmpdir"
import { testEffect } from "./lib/effect"
import { globalProjectNode } from "./lib/project"

const it = testEffect(
  AppNodeBuilder.build(LayerNode.group([Session.node, Database.node]), [
    Project.node.replace(globalProjectNode),
    SessionExecution.node.replace(SessionExecution.noopLayer),
    offlineModels,
  ]),
)

it.live("indexes existing and new history and filters restricted text and other placements", () =>
  Effect.gen(function* () {
    const sessions = yield* Session.Service
    const { db } = yield* Database.Service
    const { path } = yield* tmpdirScoped()
    const current = yield* sessions.create({ location: { directory: AbsolutePath.make(path) } })
    const previous = yield* sessions.create({ location: current.location })
    const foreign = yield* sessions.create({ location: current.location })
    const foreignWorkspace = yield* sessions.create({
      location: { ...current.location, workspaceID: Workspace.ID.make("wrk_foreign") },
    })
    yield* db
      .update(SessionTable)
      .set({ directory: AbsolutePath.make(path + "-other") })
      .where(eq(SessionTable.id, foreign.id))
      .run()

    const write = (sessionID: Session.ID, seq: number, text: string) => {
      const id = SessionMessage.ID.create()
      return db
        .insert(SessionMessageTable)
        .values({
          id,
          session_id: sessionID,
          type: "user",
          seq,
          time_created: seq,
          data: { text, time: { created: seq } },
        })
        .run()
        .pipe(Effect.as(id))
    }
    const oldest = yield* write(previous.id, 101, "Café unique historical description")
    yield* write(foreign.id, 102, "Café foreign folder")
    yield* write(foreignWorkspace.id, 103, "Café foreign workspace")
    const search = (before?: SessionMessage.ID) =>
      sessions.searchProjectHistory({
        scope: current,
        query: "café",
        limit: 1,
        before,
      })
    expect((yield* search()).matches).toMatchObject([{ sessionID: previous.id, messageID: oldest }])
    const latest = yield* write(previous.id, 104, "Café later message")
    const page = yield* search()
    expect(page).toMatchObject({ matches: [{ messageID: latest }], nextBefore: latest })
    expect((yield* search(latest)).matches).toMatchObject([{ messageID: oldest }])

    yield* db
      .update(SessionTable)
      .set({ metadata: { restricted: { [latest]: "withheld" } } })
      .where(eq(SessionTable.id, previous.id))
      .run()
    expect((yield* search()).matches).toMatchObject([{ messageID: oldest }])
    yield* db.delete(SessionMessageTable).where(eq(SessionMessageTable.id, oldest)).run()
    expect((yield* search()).matches).toEqual([])
    expect(
      yield* db.all(sql`SELECT rowid FROM session_history_index WHERE session_history_index MATCH 'later'`),
    ).toEqual([])
  }),
)
