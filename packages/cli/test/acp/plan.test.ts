import { describe, expect, test } from "bun:test"
import { Session } from "@opencode/schema/session"
import { SessionMessage } from "@opencode/schema/session-message"
import type { SessionTodo } from "@opencode/schema/session-todo"
import { ACPPlan } from "../../src/acp/plan"
import { ACPTranslate } from "../../src/acp/translate"
import { makeSession, startWire } from "./wire-fixture"

const sessionID = Session.ID.make("ses_plan")

function todo(overrides: Partial<SessionTodo.Info> & { id: string; content: string }): SessionTodo.Info {
  return {
    status: "pending",
    priority: "medium",
    ...overrides,
  }
}

describe("acp plan projection", () => {
  test("maps SessionTodo statuses, filters cancelled tasks, and preserves Redcode task metadata", () => {
    const entries = ACPPlan.entries([
      todo({ id: "t1", title: "Audit ACP", content: "Audit ACP transport", status: "completed", priority: "high" }),
      todo({ id: "t2", content: "Emit plan updates", status: "in_progress", priority: "high" }),
      todo({
        id: "t3",
        content: "Verify editor sync",
        status: "blocked",
        priority: "low",
        reason: "Waiting on user decision",
      }),
      todo({ id: "t4", content: "Dropped idea", status: "cancelled", priority: "low" }),
      todo({ id: "t5", content: "Design only task", phase: "design", status: "pending", priority: "medium" }),
    ], "build")

    expect(entries).toEqual([
      {
        content: "Audit ACP",
        priority: "high",
        status: "completed",
        _meta: { "reddb.io/task": { id: "t1", status: "completed" } },
      },
      {
        content: "Emit plan updates",
        priority: "high",
        status: "in_progress",
        _meta: { "reddb.io/task": { id: "t2", status: "in_progress" } },
      },
      {
        content: "[blocked: Waiting on user decision] Verify editor sync",
        priority: "low",
        status: "pending",
        _meta: { "reddb.io/task": { id: "t3", status: "blocked", reason: "Waiting on user decision" } },
      },
    ])
  })

  test("emits plan updates live on todo.updated events during a turn", () => {
    const ctx: ACPTranslate.TurnContext = {
      sessionID,
      cwd: "/workspace",
      start: { type: "input", id: SessionMessage.ID.make("msg_1") },
      childRouting: "parent",
      compaction: false,
    }
    const started = ACPTranslate.fold(
      ACPTranslate.initial,
      {
        id: "evt_1",
        type: "session.inbox.delivered",
        data: { sessionID, messageID: ctx.start.id, inboxID: ctx.start.id },
      } as never,
      ctx,
    )
    const folded = ACPTranslate.fold(
      started.state,
      {
        id: "evt_2",
        type: "todo.updated",
        data: {
          sessionID,
          todos: [todo({ id: "t1", content: "Ship plan updates", status: "in_progress", priority: "high" })],
        },
      } as never,
      ctx,
    )
    expect(folded.outputs).toEqual([
      {
        _tag: "SessionUpdate",
        update: {
          sessionUpdate: "plan",
          entries: [
            {
              content: "Ship plan updates",
              priority: "high",
              status: "in_progress",
              _meta: { "reddb.io/task": { id: "t1", status: "in_progress" } },
            },
          ],
        },
      },
    ])
  })

  test("replays saved todos as a plan update on session/load", async () => {
    await using acp = await startWire()
    acp.server.sessions.set("ses_plan", makeSession("ses_plan"))
    acp.server.todos.set("ses_plan", [
      { id: "t1", content: "Review PR", status: "completed", priority: "high" },
      { id: "t2", content: "Apply fixes", status: "in_progress", priority: "medium" },
    ])
    await acp.initialize()

    await acp.request("session/load", { cwd: "/workspace", sessionId: "ses_plan", mcpServers: [] })

    const plan = acp.updates.find((item) => item.update.sessionUpdate === "plan")
    expect(plan?.sessionId).toBe("ses_plan")
    expect(plan?.update).toEqual({
      sessionUpdate: "plan",
      entries: [
        {
          content: "Review PR",
          priority: "high",
          status: "completed",
          _meta: { "reddb.io/task": { id: "t1", status: "completed" } },
        },
        {
          content: "Apply fixes",
          priority: "medium",
          status: "in_progress",
          _meta: { "reddb.io/task": { id: "t2", status: "in_progress" } },
        },
      ],
    })
  })
})
