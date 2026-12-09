import type { OpenCodeClient } from "@opencode/client/effect"
import { AbsolutePath } from "@opencode/schema/schema"
import { Effect } from "effect"
import type { ACPConnection } from "./connection"
import type { Attached } from "./sessions"

export const ContextMeta = "reddb.io/context"

export type RedcodeContext = {
  readonly branch?: string
  readonly goal?: {
    readonly status: string
    readonly objective: string
  }
  readonly designs?: ReadonlyArray<{
    readonly id: string
    readonly name: string
    readonly revision: string | null
  }>
}

export const collect = Effect.fnUntraced(function* (client: OpenCodeClient, attached: Attached) {
  const [vcs, goal, designs] = yield* Effect.all(
    [
      client.vcs
        .get({ location: { directory: AbsolutePath.make(attached.cwd) } })
        .pipe(Effect.catch(() => Effect.succeed(undefined))),
      client.session.goal.get({ sessionID: attached.id }).pipe(Effect.catch(() => Effect.succeed(undefined))),
      client.session.design.list({ sessionID: attached.id }).pipe(Effect.catch(() => Effect.succeed(undefined))),
    ],
    { concurrency: "unbounded" },
  )
  const branch = vcs?.data.branch.current?.trim() || undefined
  const activeGoal =
    goal && ["active", "waiting", "paused", "blocked"].includes(goal.status)
      ? { status: goal.status, objective: goal.objective }
      : undefined
  const activeDesigns = (designs ?? [])
    .filter((item) => !item.ended)
    .map((item) => ({ id: item.id, name: item.name, revision: item.revision }))
  const payload: RedcodeContext = {
    ...(branch ? { branch } : {}),
    ...(activeGoal ? { goal: activeGoal } : {}),
    ...(activeDesigns.length > 0 ? { designs: activeDesigns } : {}),
  }
  if (!payload.branch && !payload.goal && !payload.designs) return undefined
  return payload
})

export const publish = Effect.fnUntraced(function* (
  client: OpenCodeClient,
  connection: ACPConnection.Interface,
  attached: Attached,
) {
  const context = yield* collect(client, attached)
  if (!context) return
  yield* connection.sessionUpdate({
    sessionId: attached.id,
    update: { sessionUpdate: "session_info_update", _meta: { [ContextMeta]: context } },
  })
})

export * as ACPContext from "./context"
