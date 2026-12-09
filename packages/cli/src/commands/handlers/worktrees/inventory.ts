import { Effect } from "effect"
import { WorktreeInventory } from "@opencode/core/worktree/inventory"
import type { OpenCodeClient } from "@opencode/client/promise"
import { Global } from "@opencode/util/global"
import { clientForWorktrees, project } from "./shared"

async function listSessions(client: OpenCodeClient, projectID?: string) {
  const rows: WorktreeInventory.Session[] = []
  let cursor: string | undefined
  do {
    const page = await client.session.list({
      project: projectID,
      archived: "include",
      order: "desc",
      limit: 100,
      cursor,
    })
    for (const session of page.data)
      rows.push({
        id: session.id,
        title: session.title,
        directory: session.location.directory,
        updated: Math.max(session.time.updated, session.time.viewed ?? 0, session.time.idle ?? 0),
      })
    cursor = page.cursor.next ?? undefined
  } while (cursor)
  return rows
}

export const inventoryAll = Effect.fn("cli.worktrees.inventoryAll")(function* () {
  const client = yield* clientForWorktrees()
  const projects = yield* Effect.promise(() => client.project.list({ archived: true }))
  const known = yield* Effect.forEach(projects, (project) =>
    Effect.promise(async () => ({
      canonical: project.canonical,
      sandboxes: project.sandboxes,
      registered: await client.worktree.list({ projectID: project.id }),
    })),
  )
  const sessions = yield* Effect.promise(() => listSessions(client))
  const active = yield* Effect.promise(() =>
    client.session.active().then(
      (rows) => new Set(Object.keys(rows)),
      () => undefined,
    ),
  )
  return yield* Effect.promise(() =>
    WorktreeInventory.collectAll({
      cwd: process.cwd(),
      home: Global.Path.home,
      data: Global.Path.data,
      projects: known,
      sessions,
      active,
    }),
  )
})

export const inventory = Effect.fn("cli.worktrees.inventory")(function* () {
  const context = yield* project()
  const registered = yield* Effect.promise(() => context.client.worktree.list({ projectID: context.projectID }))
  const sessions = yield* Effect.promise(() => listSessions(context.client, context.projectID))
  return yield* Effect.promise(() => WorktreeInventory.collect({ cwd: process.cwd(), registered, sessions }))
})
