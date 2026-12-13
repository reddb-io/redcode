import { Harness } from "@opencode/schema/harness"
import { UsageReporter } from "@opencode/schema/usage-reporter"
import { type Frame } from "../harness-wire"

export type AgentRuntimeMetric = {
  cost: number | null
  identity: string
  model?: string | null
  pricing?: "reported" | "estimated"
  scope: "interaction" | "session"
  status: UsageReporter.Record["status"]
  tokens: UsageReporter.Record["tokens"]
}

export type AgentRuntimeEvent =
  | { type: "activity"; text: string }
  | { type: "wait"; kind: NonNullable<Harness.Run["wait"]>["kind"]; operation?: string }
  | { type: "mcp.startup"; name: string; pending: boolean }
  | { type: "model.rerouted"; value: NonNullable<Harness.Run["modelReroute"]> }
  | {
      type: "completed"
      detail?: string
      metrics: AgentRuntimeMetric[]
      nativeID?: string
      outcome: "completed" | "failed" | "interrupted"
    }
  | { type: "request.resolved"; id: string }
  | {
      type: "request"
      detail: string
      frame: Frame
      key: string
      plan?: boolean
      questions: Harness.Request["questions"]
      session?: boolean
      supported: boolean
      title: string
    }
  | { type: "error"; text: string }
  | { type: "permissionMode"; mode: Harness.PermissionMode }
  | { type: "reasoning"; text: string }
  | { type: "session"; nativeID: string }
  | { type: "started"; turn: string }
  | { type: "text"; text: string }
  // A tool call starts; its result later updates the same call.
  | { type: "tool"; id: string; name: string; title: string; parent?: string }
  | { type: "tool.result"; id: string; status: "succeeded" | "failed" | "stopped"; output: string; diff?: string }
  // The agent's task list: replaced whole, or one item created, changed or removed.
  | { type: "todos"; todos: Harness.Todo[] }
  | { type: "todo"; id: string; content?: string; status?: Harness.Todo["status"] | "deleted" }
  | { type: "usage"; metric: AgentRuntimeMetric }

export type AgentRuntimeEventInput = {
  frame: Frame
  inputID?: string
  /** Per-turn streamed prefixes. A null value marks a fully delivered item. */
  replies?: Map<string, string | null>
  run: Harness.Run
  turn: string
}
