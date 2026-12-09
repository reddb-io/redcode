import { describe, expect, test } from "bun:test"
import type { OpenCodeClient } from "@opencode/client/effect"
import { Session } from "@opencode/schema/session"
import { Effect, Ref } from "effect"
import { ACPContext } from "../../src/acp/context"
import type { Attached } from "../../src/acp/sessions"

function makeAttached(): Attached {
  return {
    id: Session.ID.make("ses_ctx"),
    cwd: "/workspace",
    children: new Map(),
    backgroundChildren: new Set(),
    activeChildren: new Set(),
    selection: Ref.makeUnsafe({}),
  }
}

describe("acp redcode context projection", () => {
  test("collects active branch, active goal, and unended designs into reddb.io/context", async () => {
    const client = {
      vcs: { get: () => Effect.succeed({ data: { branch: { current: "main" } } }) },
      session: {
        goal: { get: () => Effect.succeed({ status: "active", objective: "Ship ACP upgrades" }) },
        design: {
          list: () =>
            Effect.succeed([
              { id: "design_1", name: "Checkout", revision: "rev_3", ended: false },
              { id: "design_2", name: "Archived", revision: "rev_1", ended: true },
            ]),
        },
      },
    } as unknown as OpenCodeClient

    const emitted: unknown[] = []
    const connection = {
      sessionUpdate: (params: unknown) =>
        Effect.sync(() => {
          emitted.push(params)
        }),
    }

    await Effect.runPromise(ACPContext.publish(client, connection as never, makeAttached()))

    expect(emitted).toEqual([
      {
        sessionId: "ses_ctx",
        update: {
          sessionUpdate: "session_info_update",
          _meta: {
            "reddb.io/context": {
              branch: "main",
              goal: { status: "active", objective: "Ship ACP upgrades" },
              designs: [{ id: "design_1", name: "Checkout", revision: "rev_3" }],
            },
          },
        },
      },
    ])
  })

  test("omits session_info_update when no branch, active goal, or active design is present", async () => {
    const client = {
      vcs: { get: () => Effect.fail(new Error("not a git repo")) },
      session: {
        goal: { get: () => Effect.succeed({ status: "done", goal: "Completed" }) },
        design: { list: () => Effect.succeed([]) },
      },
    } as unknown as OpenCodeClient

    const emitted: unknown[] = []
    const connection = {
      sessionUpdate: (params: unknown) =>
        Effect.sync(() => {
          emitted.push(params)
        }),
    }

    await Effect.runPromise(ACPContext.publish(client, connection as never, makeAttached()))
    expect(emitted).toEqual([])
  })
})
