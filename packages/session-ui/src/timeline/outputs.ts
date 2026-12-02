import type { SessionMessageAssistantTool, SessionMessageInfo } from "@opencode/client/promise"
import { delegationActivity, delegationReceipt, nativeDelegationState, type DelegationState } from "@opencode/util/delegation-activity"
import { currentToolFailed, currentToolInput, currentToolMetadata, currentToolOutput } from "../message/current-tool-state"
import { editedFiles, stepKind, toolPaths, type FileChange } from "./turn"

export type SubagentStatus = DelegationState

/** One subagent the session started, by its child session when the call recorded one. */
export type SubagentOutput = {
  /** The child session, absent while the call is still being written. */
  sessionID?: string
  /** The agent the call asked for, such as `explore`. */
  agent?: string
  /** The call's description, the subagent's task in a few words. */
  title: string
  status: SubagentStatus
  taskID?: string
  waitLabel?: string
  delivered?: boolean
}

/** A web page the session fetched, or a search it ran with how many results came back. */
export type WebSource =
  | { kind: "fetch"; url: string; failed: boolean }
  | { kind: "search"; query: string; results: number; failed: boolean }

/** A design the session published for review. */
export type DesignOutput = { id: string; title: string }

/** What a session produced and drew on, for the session's Outputs / Subagents / Sources card. */
export type SessionOutputs = {
  /** Files the session created or changed, largest change first. */
  files: FileChange[]
  designs: DesignOutput[]
  subagents: SubagentOutput[]
  web: WebSource[]
  /** Distinct files the session read. */
  filesRead: number
}

/**
 * Folds a session's projected messages into its outputs, subagents and sources. Repeated calls on one subagent,
 * page, search or design collapse into one entry that keeps the latest status.
 */
export function sessionOutputs(messages: readonly SessionMessageInfo[]): SessionOutputs {
  const tools: SessionMessageAssistantTool[] = []
  const subagents = new Map<string, SubagentOutput>()
  const web = new Map<string, WebSource>()
  const designs = new Map<string, DesignOutput>()
  const read = new Set<string>()

  const addTool = (tool: SessionMessageAssistantTool) => {
    const input = currentToolInput(tool)
    const kind = stepKind(tool.name)
    const observed = delegationActivity(tool.name, input, tool.state.status, currentToolMetadata(tool), () => currentToolOutput(tool))
    if (observed) {
      const key = observed.taskID ? `external:${observed.taskID}` : `tool:${tool.id}`
      const previous = subagents.get(key)
      const title = typeof input.task === "string" ? observed.title : previous?.title ?? observed.title
      subagents.set(key, previous?.delivered ? { ...previous, title } : { title, status: observed.status, sessionID: observed.sessionID, taskID: observed.taskID })
      return
    }

    if (kind === "agent") {
      const entry = subagent(tool, input)
      const key = entry.sessionID ?? `tool:${tool.id}`
      const previous = subagents.get(key)
      subagents.set(key, previous ? { ...entry, title: previous.title, agent: previous.agent ?? entry.agent } : entry)
      return
    }

    if (kind === "read" && tool.state.status === "completed") {
      toolPaths(tool).forEach((path) => read.add(path))
      return
    }

    if (tool.name === "webfetch" && typeof input.url === "string" && input.url) {
      web.set(`fetch:${input.url}`, { kind: "fetch", url: input.url, failed: currentToolFailed(tool) })
      return
    }

    if (tool.name === "websearch" && typeof input.query === "string" && input.query) {
      web.set(`search:${input.query}`, {
        kind: "search",
        query: input.query,
        results: searchResults(tool),
        failed: currentToolFailed(tool),
      })
      return
    }

    if (tool.name === "design_preview" && tool.state.status === "completed") {
      const metadata = currentToolMetadata(tool)
      const id = typeof metadata.id === "string" ? metadata.id : typeof input.id === "string" ? input.id : undefined
      if (!id) return
      const title = typeof input.name === "string" && input.name ? input.name : (designs.get(id)?.title ?? id)
      designs.delete(id)
      designs.set(id, { id, title })
    }
  }
  for (const message of messages) {
    if (message.type === "assistant") {
      for (const part of message.content) {
        if (part.type !== "tool") continue
        tools.push(part)
        addTool(part)
      }
    } else if (message.type === "synthetic") {
      const receipt = delegationReceipt(message.metadata, message.text)
      if (!receipt) continue
      const previous = subagents.get(receipt.key)
      subagents.set(receipt.key, { ...previous, title: previous?.title ?? receipt.title, status: receipt.status,
        sessionID: receipt.sessionID, delivered: true })
    }
  }

  return {
    files: editedFiles(tools),
    // The latest preview of each design first.
    designs: [...designs.values()].reverse(),
    subagents: [...subagents.values()],
    web: [...web.values()],
    filesRead: read.size,
  }
}

/** How many entries a group of outputs holds, for the card's collapsed summary. */
export function sessionOutputCounts(outputs: SessionOutputs) {
  return {
    outputs: outputs.files.length + outputs.designs.length,
    subagents: outputs.subagents.length,
    sources: outputs.web.length + (outputs.filesRead > 0 ? 1 : 0),
  }
}

function subagent(tool: SessionMessageAssistantTool, input: Record<string, unknown>): SubagentOutput {
  const metadata = currentToolMetadata(tool)
  // The current tool records `sessionID`; the earlier `task` tool recorded `sessionId`.
  const sessionID = [metadata.sessionID, metadata.sessionId].find(
    (value): value is string => typeof value === "string" && value.length > 0,
  )
  const agent = [input.agent, input.subagent_type].find(
    (value): value is string => typeof value === "string" && value.length > 0,
  )
  const title = typeof input.description === "string" && input.description ? input.description : (agent ?? "")

  return { sessionID, agent, title, status: nativeDelegationState(tool.state.status, metadata) }
}

// A search's result list is a markdown heading per result, `## [title](url)`; older providers listed bare URLs.
function searchResults(tool: SessionMessageAssistantTool) {
  const output = currentToolOutput(tool)
  if (!output) return 0
  const headings = output.match(/^## \[[^\]]*\]\([^)]+\)/gm)?.length ?? 0
  if (headings > 0) return headings
  return output.match(/^https?:\/\/\S+$/gm)?.length ?? 0
}
