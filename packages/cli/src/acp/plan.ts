import type { PlanEntry, SessionUpdate } from "@agentclientprotocol/sdk/unstable"
import type { OpenCodeClient } from "@opencode/client/effect"
import { SessionTodo } from "@opencode/schema/session-todo"
import { Effect } from "effect"
import type { ACPConnection } from "./connection"
import type { Attached } from "./sessions"

const TaskMeta = "reddb.io/task"

export function entries(todos: ReadonlyArray<SessionTodo.Info>, agent?: string): PlanEntry[] {
  const scoped = agent ? SessionTodo.forAgent(todos, agent) : todos
  return scoped
    .filter((todo) => todo.status !== "cancelled")
    .map((todo): PlanEntry => {
      const title = SessionTodo.label(todo)
      const content =
        todo.status === "blocked" ? (todo.reason?.trim() ? `[blocked: ${todo.reason.trim()}] ${title}` : `[blocked] ${title}`) : title
      return {
        content,
        priority: priorityOf(todo.priority),
        status: statusOf(todo.status),
        _meta: {
          [TaskMeta]: {
            id: todo.id,
            status: todo.status,
            ...(todo.phase ? { phase: todo.phase } : {}),
            ...(todo.reason ? { reason: todo.reason } : {}),
          },
        },
      }
    })
}

export function update(todos: ReadonlyArray<SessionTodo.Info>, agent?: string): SessionUpdate {
  return { sessionUpdate: "plan", entries: entries(todos, agent) }
}

export const replay = Effect.fnUntraced(function* (
  client: OpenCodeClient,
  connection: ACPConnection.Interface,
  attached: Attached,
  agent?: string,
) {
  const todos = yield* client.session.todo.list({ sessionID: attached.id }).pipe(Effect.catch(() => Effect.succeed([])))
  const list = entries(todos, agent)
  if (list.length === 0) return
  yield* connection.sessionUpdate({
    sessionId: attached.id,
    update: { sessionUpdate: "plan", entries: list },
  })
})

function priorityOf(priority: string): PlanEntry["priority"] {
  if (priority === "high" || priority === "low") return priority
  return "medium"
}

function statusOf(status: SessionTodo.Info["status"]): PlanEntry["status"] {
  if (status === "completed") return "completed"
  if (status === "in_progress") return "in_progress"
  return "pending"
}

export * as ACPPlan from "./plan"
