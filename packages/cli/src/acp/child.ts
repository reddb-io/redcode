import type { SessionUpdate } from "@agentclientprotocol/sdk/unstable"

export const UpdateMethod = "opencode/session/child_update"

export type Session = {
  readonly id: string
  readonly parentID: string
  readonly depth: number
  readonly title?: string
  readonly cwd?: string
}

export type Event =
  | { readonly type: "update"; readonly update: SessionUpdate }
  | {
      readonly type: "status"
      readonly status: "created" | "running" | "completed" | "failed" | "interrupted"
      readonly error?: { readonly type: string; readonly message: string }
    }

export type Update = {
  readonly rootSessionId: string
  readonly childSessionId: string
  readonly parentSessionId: string
  readonly depth: number
  readonly title?: string
  readonly cwd?: string
} & Event

export function update(rootSessionID: string, child: Session, event: Event): Update {
  return {
    rootSessionId: rootSessionID,
    childSessionId: child.id,
    parentSessionId: child.parentID,
    depth: child.depth,
    ...(child.title ? { title: child.title } : {}),
    ...event,
  }
}

export function statusUpdate(child: Session, event: Extract<Event, { type: "status" }>): SessionUpdate {
  const association = { sessionUpdate: "subagent_update" as const, sessionId: child.id }
  switch (event.status) {
    case "created":
      return { ...association, title: child.title, cwd: child.cwd }
    case "running":
      return { ...association, state: { state: "running" } }
    case "completed":
      return { ...association, state: { state: "idle", stopReason: "end_turn" } }
    case "interrupted":
      return { ...association, state: { state: "idle", stopReason: "cancelled" } }
    case "failed":
      return {
        ...association,
        state: {
          state: "idle",
          stopReason: "error",
          ...(event.error ? { error: { code: -32000, message: event.error.message } } : {}),
        },
      }
  }
}

export function project(sessionUpdate: SessionUpdate, child: Session) {
  const projected = { ...sessionUpdate }
  projected._meta = { ...projected._meta, ...meta(child) }
  if (projected.sessionUpdate === "tool_call" || projected.sessionUpdate === "tool_call_update") {
    projected.toolCallId = toolCallID(child, projected.toolCallId)
    if (projected.title) projected.title = prefixTitle(child, projected.title)
  }
  return projected
}

export function meta(child: Session) {
  return {
    "opencode/child-session": {
      id: child.id,
      parentID: child.parentID,
      depth: child.depth,
      ...(child.title ? { title: child.title } : {}),
    },
  }
}

export function toolCallID(child: Session | undefined, id: string) {
  return child ? `${child.id}:${id}` : id
}

export function prefixTitle(child: Session | undefined, value: string) {
  return child?.title ? `${child.title}: ${value}` : value
}

export * as ACPChild from "./child"
