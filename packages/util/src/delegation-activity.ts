import { delegationLabel } from "./delegation-label.js"

export type DelegationState = "running" | "waiting" | "done" | "failed" | "interrupted" | "unknown"

const executors = { codex: "Codex", claude: "Claude", redcode: "Redcode" } as const
export const delegationStateText = {
  running: "Running",
  waiting: "Waiting",
  done: "Done",
  failed: "Failed",
  interrupted: "Interrupted",
  unknown: "Unknown",
} satisfies Record<DelegationState, string>

function state(value: unknown): DelegationState {
  switch (value) {
    case "starting":
    case "running":
      return "running"
    case "waiting":
      return "waiting"
    case "completed":
      return "done"
    case "error":
    case "failed":
      return "failed"
    case "cancelled":
    case "interrupted":
      return "interrupted"
    default:
      return "unknown"
  }
}

function object(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value)
}

function decode(text?: string): unknown {
  if (!text) return
  try {
    return JSON.parse(text)
  } catch {
    return
  }
}

/** Compact, safe to persist alongside the full result. A harness childID is not a native session ID. */
export function delegationSnapshot(result: unknown) {
  if (!object(result)) return
  const { driver, taskID, childID, status } = result
  if (
    (driver !== "codex" && driver !== "claude" && driver !== "redcode") ||
    typeof taskID !== "string" ||
    !taskID ||
    typeof childID !== "string" ||
    !childID ||
    typeof status !== "string"
  )
    return
  return { driver, taskID, childID, status } as const
}

export function delegationActivity(
  tool: string,
  input: Record<string, unknown>,
  status?: string,
  metadata?: Record<string, unknown>,
  output?: string | (() => string | undefined),
) {
  const label = delegationLabel(tool, input)
  const update =
    tool === "external_delegate"
      ? input.action === "status" || input.action === "cancel"
      : /^(?:(?:mcp__redcode__|redcode\/))?redcode_task_(?:status|cancel)$/.test(tool)
  if (!label && !update) return
  const snapshot =
    status === "completed"
      ? (delegationSnapshot(metadata?.delegation) ??
        delegationSnapshot(decode(typeof output === "function" ? output() : output)))
      : undefined
  if (update && (!snapshot || input.taskID !== snapshot.taskID)) return
  if (snapshot && label && snapshot.driver !== input.driver) return
  if (snapshot && label && typeof input.requestID === "string" && input.requestID !== snapshot.taskID) return
  const title = label ?? executors[snapshot!.driver]
  const observed = snapshot
    ? state(snapshot.status)
    : status === "error"
      ? "failed"
      : status === "completed"
        ? "unknown"
        : "running"
  return {
    title,
    status: observed as DelegationState,
    taskID: snapshot?.taskID,
    sessionID: snapshot?.driver === "redcode" ? snapshot.childID : undefined,
  }
}

/** A receipt in the parent's transcript is evidence of delivery, even after reconnect. */
export function delegationReceipt(metadata: Record<string, unknown> | undefined, text: string) {
  if (metadata?.source === "subagent" && typeof metadata.childID === "string") {
    const status = state(metadata.state)
    if (!terminal(status)) return
    return {
      key: metadata.childID,
      title: typeof metadata.agent === "string" ? metadata.agent : "Redcode",
      status,
      sessionID: metadata.childID,
    }
  }
  if (metadata?.source !== "external-delegation" || typeof metadata.taskID !== "string") return
  const snapshot =
    delegationSnapshot(metadata.delegation) ??
    delegationSnapshot(decode(/^<delegated_task_result>\s*([\s\S]*?)\s*<\/delegated_task_result>$/.exec(text)?.[1]))
  if (!snapshot || snapshot.taskID !== metadata.taskID) return
  const status = state(snapshot.status)
  if (!terminal(status)) return
  return {
    key: `external:${snapshot.taskID}`,
    title: executors[snapshot.driver],
    status,
    sessionID: snapshot.driver === "redcode" ? snapshot.childID : undefined,
  }
}

export function terminal(status: DelegationState) {
  return status === "done" || status === "failed" || status === "interrupted"
}

export function liveChildState(
  pendingRequest: boolean,
  running: boolean,
  outcome?: string,
): DelegationState | undefined {
  if (pendingRequest) return "waiting"
  if (running) return "running"
  if (outcome === "succeeded") return "done"
  if (outcome === "failed" || outcome === "interrupted") return outcome
}

export function nativeDelegationState(call: string, metadata: Record<string, unknown>): DelegationState {
  if (call === "error") return "failed"
  if (call !== "completed") return "running"
  return typeof metadata.status === "string" ? state(metadata.status) : "done"
}
