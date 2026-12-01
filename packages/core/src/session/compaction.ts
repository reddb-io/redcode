export * as SessionCompaction from "./compaction.js"

import {
  AIError,
  type ContentPart,
  InvalidProviderOutputError,
  InvalidRequestError,
  isContextOverflowFailure,
  LLMClient,
  LLMEvent,
  LLMRequest,
  Message,
  type ToolEntry,
  UnknownProviderError,
  type Usage,
} from "@opencode/ai"
import type { StreamOptions } from "@opencode/ai/route"
import type { SessionCompactionResult } from "@opencode/plugin/effect/session"
import type { SessionError } from "@opencode/schema/session-error"
import { makeLocationNode } from "@opencode/util/effect/app-node"
import { Redact } from "@opencode/util/redact"
import { and, eq, sql } from "drizzle-orm"
import { Context, Duration, Effect, Exit, Fiber, Layer, Result, Schema, Scope, Stream } from "effect"
import { Bus } from "../bus.js"
import { Agent } from "../agent.js"
import { HookRuntime } from "../hook.js"
import { Config } from "../config.js"
import { Git } from "../git.js"
import { Database } from "../database/database.js"
import { DesignStore } from "../design/store.js"
import { MonitorTable } from "../monitor/sql.js"
import { llmClient } from "../effect/app-node-platform.js"
import { ModelLimit } from "../model-limit.js"
import { Model } from "../model.js"
import { undescribedLimit } from "../plugin/provider/catalog-limits.js"
import { Intelligence } from "../intelligence.js"
import { IntelligenceClassification } from "../intelligence/classification.js"
import { IntelligenceSettings } from "../intelligence/settings.js"
import { Instructions } from "../instructions/index.js"
import { modelLimitNode } from "#model-limit-node"
import { State } from "../state.js"
import { Token } from "../util/token.js"
import type { SessionContext } from "./context.js"
import { SessionEvent } from "./event.js"
import { SessionGuardLog } from "./guard-log.js"
import { AuxDeadline } from "./aux-deadline.js"
import { SessionHistory } from "./history.js"
import type { SessionMessage } from "./message.js"
import { SessionModelRequest } from "./model-request.js"
import { SessionRunnerModel } from "./runner/model.js"
import { SessionProviderContext } from "./provider-context.js"
import { SessionRepositoryStatus } from "./repository-status.js"
import { SessionRunnerRetry } from "./runner/retry.js"
import { SessionStore } from "./store.js"
import { SessionTodoStore } from "./todo-store.js"
import { toLLMMessages } from "./runner/to-llm-message.js"
import { SessionToolOutputPrune } from "./tool-output-prune.js"
import { contentFilterError, toSessionError } from "./to-session-error.js"
import { SessionUsage } from "./usage.js"
import { VaultRestricted } from "../vault/restricted.js"

export type Settings = {
  auto: boolean
  /** Prepare the automatic summary shortly before it is due. */
  background?: boolean
  /** Tokens or a percentage kept free below the model's input limit before compacting. */
  buffer?: number | string
  /** Tokens of recent conversation kept verbatim beside the summary. Unset scales with the window. */
  keep?: number
  /** Maximum number of recent user exchanges kept verbatim. */
  keepTurns?: number
  summaryMaxTokens?: number
}

export type Editor = {
  configure: (settings: Partial<Settings>) => void
}

export type Trigger =
  /** `overflow`: the provider just rejected this context as too long. */
  | {
      readonly reason: "auto" | "overflow"
      readonly context: SessionContext.Loaded
      readonly estimate?: PromptEstimate
    }
  /** `inputID` is the `/compact` inbox item, whose message shows the outcome; `focus` steers its summary. */
  | {
      readonly reason: "manual"
      readonly context: SessionContext.Loaded
      readonly inputID: SessionMessage.ID
      readonly focus?: string
    }

export type Outcome =
  /** Only `auto` skips: the context fits, or automatic compaction is off. */
  | { readonly status: "skipped" }
  | { readonly status: "completed" }
  | { readonly status: "failed"; readonly error: SessionError.Error }

export interface Interface extends State.Transformable<Editor> {
  readonly compact: (trigger: Trigger) => Effect.Effect<Outcome>
  /** Cancels a summary prepared in the background for the Session. */
  readonly discard: (sessionID: SessionContext.Loaded["session"]["id"]) => Effect.Effect<void>
  /**
   * A chronological reminder to wrap up once the context is nearly full while automatic compaction is off or
   * paused. It reads what the latest automatic check measured, so it trails that check by one boundary, also across
   * drains; a completed compaction or a check with room to spare clears it.
   */
  readonly wrapUp: (sessionID: SessionContext.Loaded["session"]["id"]) => Instructions.List
}

export class Service extends Context.Service<Service, Interface>()("@opencode/SessionCompaction") {}

/** A summary fills `text` and `recent`; a native compaction fills `providerContext`. */
type Result = {
  readonly text: string
  // todo: this should become a msg reference, we shouldnt be stringifying the recent history (confuses some models...)
  readonly recent: string
  // todo: consolidate these 2
  readonly providerState?: SessionMessage.ProviderState
  readonly providerContext?: SessionProviderContext.Info
  readonly metadata?: Record<string, unknown>
}

type Failure = {
  readonly error: SessionError.Error
}

type Prepared = Effect.Success<ReturnType<SessionModelRequest.Interface["compaction"]>>

type Streamed = {
  readonly text: string
  readonly providerState?: SessionMessage.ProviderState
  readonly usage?: SessionUsage.Recorded
}

/** A summary prepared in the background for the first `count` messages of the history `key` fingerprints. */
type Draft = {
  readonly key: string
  readonly count: number
  readonly fiber: Fiber.Fiber<Streamed | undefined>
}

const NOTHING_TO_COMPACT: Failure = { error: { type: "compaction.unavailable", message: "Nothing to compact yet" } }
/** After each "too long" rejection, the next attempt aims at this share of the first rejected request's size. */
const SHRINK_STEPS = [0.7, 0.5, 0.35]
// The least of the window kept free for the last reply before compaction and for the summary itself.
const RESERVE_MIN = 16_000
/** A common window size, assumed for the compaction request when the model's window is unknown. */
const UNKNOWN_WINDOW = 200_000
/** The most a summary is ever asked for, as `SessionModelRequest` sizes the compaction request's output. */
const SUMMARY_OUTPUT_MAX = 32_000
const TOOL_OUTPUT_MAX_CHARS = 1_250
const IMAGE_TOKEN_ESTIMATE = 1_500
const PDF_TOKEN_ESTIMATE = 2_000
const INEFFECTIVE_LIMIT = 2
const EFFECTIVE_SHARE = 0.85
const ANCHOR_OPEN = "<session-anchors>"
const ANCHOR_CLOSE = "</session-anchors>"
/** Room an elision marker takes beside the head and tail it separates. */
const ELISION_MARKER_TOKENS = 16
/** The wrap-up reminder is due once the context fills this share of the compaction threshold. */
const WRAP_UP_SHARE = 0.95
/** Background preparation starts at most this many tokens, and at most 10% of the threshold, below it. */
const PREPARE_BAND = 8_000
const WRAP_UP_KEY = Instructions.Key.make("session/compaction-wrap-up")

export const WRAP_UP =
  "Context is nearly full and cannot be compacted automatically right now. Finish the current step, record progress in the task list, and stop calling tools unless essential. If work remains, end with a short handoff: what is done, what is left, and the next step."

/**
 * Tokens of recent history kept verbatim: `keep.tokens` when configured, otherwise a tenth of the usable window
 * clamped to [8k, 60k], and never more than a quarter of that window, so a small window still has something older
 * to summarize.
 */
export const tailBudget = (usable: number, configured?: number) => {
  if (configured !== undefined) return configured
  const proportional = Math.min(60_000, Math.max(8_000, Math.floor(usable * 0.1)))
  return Math.max(0, Math.min(proportional, Math.floor(usable * 0.25)))
}

/** The latest request stays verbatim up to a quarter of the usable window clamped to [2k, 15k], or the tail. */
export const requestBudget = (usable: number, tail: number) =>
  Math.max(tail, Math.min(15_000, Math.max(2_000, Math.floor(usable * 0.25))))

/**
 * Keeps a bounded head and tail of a text over `budget` tokens, with a marker saying how much of the middle was
 * dropped. Cuts by code points, so a surrogate pair is never split, whatever the script.
 */
export const elideMiddle = (text: string, budget: number) => {
  if (Token.estimate(text) <= budget) return text
  const side = Math.max(0, Math.floor(budget * 2))
  let start = 0
  let end = text.length
  for (let kept = 0; kept < side && start < end; kept++) {
    const next = start + (text.codePointAt(start)! > 0xffff ? 2 : 1)
    if (next >= end) break
    start = next
    const high = text.charCodeAt(end - 2)
    const low = text.charCodeAt(end - 1)
    end -= high >= 0xd800 && high <= 0xdbff && low >= 0xdc00 && low <= 0xdfff ? 2 : 1
  }
  const elided = Number.isNaN(side) ? 0 : Token.estimate(text.slice(start, end))
  return [text.slice(0, start), `\n[middle elided: ${elided} tokens]\n`, text.slice(end)].join("")
}

/** Where the window in use came from, for the message a session that cannot be compacted ends with. */
export type Fit = {
  /** The context window in use, in tokens; 0 when unknown. */
  readonly window: number
  readonly source: string
  /** The compaction threshold: the most a checkpoint may leave in the window. */
  readonly cap: number
  /** The fixed part of every request: system prompt, instructions and tool definitions. */
  readonly overhead: number
  /** Tokens the verbatim part may take under the threshold with the fixed part and the summary beside it. */
  readonly room: number
  /** The history as the check that triggered the compaction measured it. */
  readonly size: number
  readonly providerID: string
  readonly modelID: string
}

/** The window an endpoint gets for a model it reports no limit for and the catalog does not list. */
export const GUESSED_WINDOW = undescribedLimit.context

/**
 * The one message a session gets when no checkpoint can bring its history under the window in use: the numbers,
 * where the window came from, and what to do about it. `remaining` is the least a checkpoint would leave.
 */
export const unfitMessage = (fit: Fit, remaining: number) =>
  `Compaction cannot bring this conversation under the context window: ${fit.size.toLocaleString("en-US")} tokens of history, at least ${remaining.toLocaleString("en-US")} after compaction (the system prompt, instructions and tool definitions take ${fit.overhead.toLocaleString("en-US")}), against a window of ${fit.window.toLocaleString("en-US")} tokens (${fit.source}). Pick a model with a larger context window, or set providers.${fit.providerID}.models.${fit.modelID}.limit.context in the configuration if the provider allows more.`

/**
 * Names where the window in use came from. The resolved model carries no provenance, so what a provider reported and
 * what the catalog knows are told apart only from a lesson, the configuration, or the guess an endpoint gets when
 * neither it nor the catalog describes the model.
 */
export const windowSource = (input: {
  readonly providerID: string
  readonly modelID: string
  readonly declared: { readonly context: number; readonly input?: number }
  readonly learned?: number
  readonly configured: boolean
}) => {
  const catalog = input.declared.input || input.declared.context
  if (input.learned !== undefined && input.learned > 0 && (catalog <= 0 || input.learned < catalog))
    return `learned from a refusal by ${input.providerID}`
  if (input.declared.context === GUESSED_WINDOW && !input.declared.input)
    return `a guess: ${input.providerID} reported no context size for ${input.modelID}, and the models catalog does not list it`
  if (input.configured) return `set in the configuration for ${input.providerID}/${input.modelID}`
  return `from the ${input.providerID} model list or the models catalog`
}

/** Under 5% of the threshold left: nothing else will free room, so the model is asked to finish cleanly. */
export const wrapUpDue = (input: { readonly used: number; readonly ceiling: number }) =>
  Number.isFinite(input.ceiling) && input.ceiling > 0 && input.used >= input.ceiling * WRAP_UP_SHARE

/**
 * Whether to start preparing the automatic summary: only in the band just below the threshold, where one will likely
 * be needed within a few steps, and never beside a preparation already running for the Session.
 */
export const shouldPrepare = (input: {
  readonly enabled: boolean
  readonly preparing: boolean
  readonly estimate: number
  readonly ceiling: number
}) =>
  input.enabled &&
  !input.preparing &&
  Number.isFinite(input.ceiling) &&
  input.estimate < input.ceiling &&
  input.estimate >= input.ceiling - Math.min(PREPARE_BAND, Math.floor(input.ceiling * 0.1))

export type Guard = { readonly request?: string; readonly ineffective: number; readonly paused?: string }

/** The metadata is durable across a process restart and compatible with the legacy pause shape. */
export function guardFromMetadata(metadata: SessionContext.Loaded["session"]["metadata"]): Guard {
  const value = metadata?.compaction
  if (!value || typeof value !== "object" || Array.isArray(value)) return { ineffective: 0 }
  const data = value as Record<string, unknown>
  const paused = data.paused
  const hold =
    paused && typeof paused === "object" && !Array.isArray(paused) ? (paused as Record<string, unknown>) : undefined
  return {
    request: typeof data.request === "string" ? data.request : typeof data.turn === "string" ? data.turn : undefined,
    ineffective: typeof data.ineffective === "number" && data.ineffective > 0 ? data.ineffective : 0,
    paused: typeof hold?.after === "string" ? hold.after : undefined,
  }
}

export function nextGuard(current: Guard, request: string | undefined, after: number, ceiling: number): Guard {
  const ineffective =
    after < ceiling * EFFECTIVE_SHARE ? 0 : (current.request === request ? current.ineffective : 0) + 1
  return ineffective >= INEFFECTIVE_LIMIT ? { request, ineffective, paused: request ?? "" } : { request, ineffective }
}

export const guardPaused = (guard: Guard, request: string | undefined) =>
  guard.paused !== undefined && guard.paused === (request ?? "")

export function stripAnchors(text: string) {
  const end = text.trimEnd()
  if (!end.endsWith(ANCHOR_CLOSE)) return text.trim()
  const start = end.lastIndexOf(ANCHOR_OPEN)
  return start < 0 ? text.trim() : end.slice(0, start).trim()
}

/**
 * Verbatim user requests and file references survive a model-written checkpoint under a fixed budget. Secrets do not:
 * everything is redacted before it is cut to size, and earlier anchors are redacted again as they are carried forward,
 * so a checkpoint written before redaction stops passing its secrets on.
 */
export function buildAnchors(messages: ReadonlyArray<SessionMessage.Info>, previous?: string) {
  const users = messages.filter((message) => message.type === "user").map((message) => Redact.redact(message.text))
  const references = users.flatMap(
    (text) =>
      text.match(/https?:\/\/[^\s<>"'`]+|(?:\.{1,2}\/|~\/)[^\s<>"'`]+|\b[\w.-]{1,256}\.[a-zA-Z][\w]{0,5}\b|#\d+/gu) ??
      [],
  )
  const files = messages.flatMap((message) =>
    message.type !== "assistant"
      ? []
      : message.content.flatMap((part) => {
          if (
            part.type !== "tool" ||
            !part.state.input ||
            typeof part.state.input !== "object" ||
            Array.isArray(part.state.input)
          )
            return []
          const input = part.state.input as Record<string, unknown>
          const path = input.filePath ?? input.file_path ?? input.path
          return typeof path === "string" && path ? [Redact.redact(path)] : []
        }),
  )
  const start = previous?.lastIndexOf(ANCHOR_OPEN) ?? -1
  const end = previous?.lastIndexOf(ANCHOR_CLOSE) ?? -1
  const prior =
    previous && start >= 0 && end > start ? Redact.redact(previous.slice(start + ANCHOR_OPEN.length, end).trim()) : ""
  const reloadPrefix = 'Reload skill with skill {"name":'
  const skillsHeading = "Skill instructions left the active context. Reload before relying on them:"
  const skills = new Set(prior.split("\n").filter((line) => line.startsWith(reloadPrefix)))
  const handles = new Set<string>()
  for (const message of messages) {
    if (message.type !== "assistant") continue
    for (const part of message.content) {
      if (part.type !== "tool" || part.state.status !== "completed") continue
      const metadata = part.state.metadata
      if (!metadata) continue
      if (part.name === "skill" && typeof metadata.name === "string" && metadata.name.length <= 128) {
        const line = `${reloadPrefix}${JSON.stringify(Redact.redact(metadata.name))}}`
        skills.delete(line)
        skills.add(line)
      }
      const safeID = (value: unknown): value is string =>
        typeof value === "string" && /^[A-Za-z0-9_-]{1,128}$/.test(value)
      if ((part.name === "task" || part.name === "subagent") && safeID(metadata.sessionID))
        handles.add(`Subagent session ${Redact.redact(metadata.sessionID)}`)
      if (part.name === "design_preview" && safeID(metadata.designID) && safeID(metadata.revision))
        handles.add(`Design ${Redact.redact(metadata.designID)}, revision ${Redact.redact(metadata.revision)}`)
      if (safeID(metadata.monitorID)) handles.add(`Monitor ${Redact.redact(metadata.monitorID)}`)
    }
  }
  const sections = [
    users.length
      ? `User requests, newest first:\n${users
          .slice(-4)
          .toReversed()
          .map((text) => `- ${JSON.stringify(Array.from(text).slice(0, 600).join(""))}`)
          .join("\n")}`
      : "",
    skills.size ? `${skillsHeading}\n${[...skills].slice(-12).join("\n")}` : "",
    handles.size
      ? `Durable work references (check current status before acting):\n${[...handles].slice(-12).join("\n")}`
      : "",
    files.length
      ? `Files seen in tool calls:\n${[...new Set(files)]
          .slice(-40)
          .map((file) => `- ${file}`)
          .join("\n")}`
      : "",
    references.length
      ? `Identifiers from user requests:\n${[...new Set(references)]
          .slice(-40)
          .map((item) => `- ${item}`)
          .join("\n")}`
      : "",
    prior
      ? `Earlier anchors:\n${prior
          .split("\n")
          .filter((line) => line !== skillsHeading && !line.startsWith(reloadPrefix))
          .join("\n")}`
      : "",
  ].filter(Boolean)
  if (!sections.length) return ""
  const content = sections.join("\n\n")
  const points = Array.from(content)
  const head = points.slice(0, 16_000).join("")
  const bounded = Token.estimate(head) <= 4_000 ? head : points.slice(0, 8_000).join("")
  return `${ANCHOR_OPEN}\n${bounded.replace(/<(\/?)(session-anchors)/giu, "‹$1$2")}\n${ANCHOR_CLOSE}`
}

const SUMMARY_TEMPLATE = `You MUST use every section in this format. Write "(none)" when a section does not apply. Do not include the <template> tags in your response.
<template>
## Objective
- [one or two brief sentences describing what the user is trying to accomplish]

## Requirements
- [constraints, preferences, requirements, and scope boundaries stated by the user, or "(none)"]

## Decisions
- [decisions already made and why, or "(none)"]

## Work State
Break the objective into smaller goals and report which are completed, which are being worked on, and which are blocked.
### Completed
- [goals that have been completed; otherwise "(none)"]

### Active
- [goals currently being worked on; otherwise "(none)"]

### Blocked
- [anything blocking progress, and why; otherwise "(none)"]

## Next Move
1. [ordered list of next actions, or "(none)"]

## Relevant Files
List the files and directories, other than the current working directory, that another agent would need to open to continue this work. Include at most 15, most important first. Do not list every file that was read or changed. Include paths outside the current working directory when relevant. If none, write "(none)".
- \`[file or directory path]\`: [brief reason it matters]

## Important Context
- [facts the next agent cannot continue without and cannot easily find on its own; or "(none)"]
</template>`

const SUMMARY_RULES = `Rules:
- Keep each section concise. Use terse, single-line bullets, not prose paragraphs or nested lists.
- Prefer short references over detailed restatement. It is fine to leave out information the next agent can recover from the code or the files listed above.
- Preserve exact file paths, symbols, commands, error strings, URLs, and identifiers.
- Carry forward only user questions or requests that remain unanswered or require further action. Do not repeat ones that newer history has answered or resolved. Preserve exact wording when carrying one forward.
- Preserve consequential workflow state, including whether changes are uncommitted, committed, pushed, under review, or merged.
- Record active tasks, blocked work, delegated sessions, relevant design revisions and pending waits with the durable IDs you have. Treat the latest user request and current runtime state as authoritative; recover missing details from session_history rather than assuming that old work is still active.
- Never reproduce credentials, tokens, API keys, passwords, private keys, or connection strings, not even in part. Refer to one by what it is instead, such as "the GitHub token the user provided".
- Do not mention the summary process or that context was compacted.`

export const buildPrompt = (update: boolean, legacy = false, focus?: string) => {
  const shared = [
    ...(focus
      ? [`Focus: ${focus}\nGive what this focus names the most detail in the summary; keep the rest brief.`]
      : []),
    "Summarize only what the user and the assistant said and did. Leave out instructions and setup the assistant was given rather than told by the user: repository conventions, instruction files such as AGENTS.md, and environment details like the session ID. The next agent receives current versions of all of these separately.",
    SUMMARY_TEMPLATE,
    SUMMARY_RULES,
    "Do not continue the task or call tools.",
    "Return only the structured summary in the requested format. Do not include a preamble, explanation, or other commentary.",
  ]
  if (!update) {
    return [
      "You MUST summarize the conversation above into a structured summary that will be given to another agent to resume the work.",
      ...shared,
    ].join("\n\n")
  }
  return [
    "Update the existing checkpoint in the conversation above into one consolidated summary.",
    // Before #48058 (Sep 2026), summaries kept nearly everything: every file touched, per-edit changelogs,
    // restated AGENTS.md conventions, and an "Additional Context" section that grew on every update. The
    // preserve-first update prompt would carry that detail forward indefinitely, so a checkpoint from that
    // template is rewritten once at the current level of detail. The rewrite uses the new headings, so later
    // updates skip this. Remove once no session still in use has a latest checkpoint older than #48058.
    ...(legacy
      ? [
          "The existing checkpoint was written with an earlier format that recorded far more detail than this one asks for. Rewrite it at the level of detail described below rather than carrying its detail forward. Keep its requirements, decisions, and open questions; they came from earlier conversation with the user.",
        ]
      : []),
    "Newer history always takes precedence over the existing checkpoint. Preserve previous information unless newer history clearly contradicts, supersedes, resolves, or makes it stale. If something is no longer relevant to continuing the work, you may remove it.",
    "Incorporate newer requirements, decisions, progress, and context. Reconcile Work State and Next Move: move completed work out of Active, remove resolved blockers and answered questions, and preserve unresolved or pending work.",
    "Return only the updated Markdown sections. Do not reproduce the `<conversation-checkpoint>`, `<summary>`, or `<recent-context>` wrapper tags from the previous checkpoint.",
    ...shared,
  ].join("\n\n")
}

const NUDGE =
  "The previous response did not fill in the required summary template. Do not call tools. Return the summary as text using the exact section headings from the template."

const repairPrompt = (text: string) =>
  [
    "A review found that the checkpoint below states restricted content: a credential, secret, personal data or another confidential value.",
    'Rewrite it with the same sections and headings, keeping every fact the next agent needs, but leave every such value out. Refer to one only by what it is, such as "the password the user gave".',
    "Do not call tools. Return only the rewritten checkpoint.",
    `<checkpoint>\n${Redact.redact(text)}\n</checkpoint>`,
  ].join("\n\n")

/** Summaries written with the previous template carry this catch-all heading. */
const LEGACY_HEADING = "## Additional Context"
const SUMMARY_HEADINGS = [
  "## Objective",
  "## Requirements",
  "## Decisions",
  "## Work State",
  "### Completed",
  "### Active",
  "### Blocked",
  "## Next Move",
  "## Relevant Files",
  "## Important Context",
]

/** A partial checkpoint must never replace the history it was meant to preserve. */
export function validSummary(text: string) {
  const lines = text.replaceAll("\r\n", "\n").split("\n")
  const positions = SUMMARY_HEADINGS.map((heading) => lines.findIndex((line) => line.trim() === heading))
  return positions.every(
    (position, index) =>
      position >= 0 &&
      (index === 0 || position > positions[index - 1]!) &&
      (index === 3 || lines.slice(position + 1, positions[index + 1] ?? lines.length).some((line) => line.trim())),
  )
}

export const layer = Layer.effect(
  Service,
  Effect.gen(function* () {
    const bus = yield* Bus.Service
    const llm = yield* LLMClient.Service
    const db = (yield* Database.Service).db
    const limits = yield* ModelLimit.Service
    const intelligence = yield* IntelligenceSettings.Service
    const evaluator = yield* Intelligence.Service
    const models = yield* SessionRunnerModel.Service
    const modelsCatalog = yield* Model.Service
    const agents = yield* Agent.Service
    const requests = yield* SessionModelRequest.Service
    const config = yield* Config.Service
    const git = yield* Git.Service
    const hooks = yield* HookRuntime.Service
    const guards = yield* SessionGuardLog.Service
    const store = yield* SessionStore.Service
    const todos = yield* SessionTodoStore.Service
    const designs = yield* DesignStore.Service
    const scope = yield* Scope.Scope

    const state = State.create<Settings, Editor>({
      name: "session-compaction",
      initial: () => ({ auto: true }),
      editor: (settings) => ({
        configure: (update) => {
          Object.assign(settings, update)
        },
      }),
    })

    /** Sessions whose latest automatic check found the context nearly full with nothing able to compact it. */
    const pressed = new Set<SessionContext.Loaded["session"]["id"]>()
    const drafts = new Map<SessionContext.Loaded["session"]["id"], Draft>()

    const compact = Effect.fn("SessionCompaction.compact")(function* (trigger: Trigger): Effect.fn.Return<Outcome> {
      const settings = state.get()
      const context = trigger.context

      // Only the user compacts when automatic compaction is off, overflow included.
      if (trigger.reason === "overflow" && !settings.auto) return { status: "skipped" }
      const declared = context.model.limit
      const observed = yield* limits.get(context.model.ref.providerID, context.model.ref.id, {
        context: declared.context,
        input: declared.input,
      })
      const catalog = declared.input || declared.context
      const learned = observed && ModelLimit.inputOf(observed, declared.output)
      const limit =
        learned && learned > 0 ? { ...declared, input: catalog > 0 ? Math.min(catalog, learned) : learned } : declared
      const ceiling = calculateCeiling(limit, settings.buffer)
      // An unknown window never triggers auto compaction, but the compaction request still needs a size to aim for.
      const cap = Number.isFinite(ceiling)
        ? ceiling
        : calculateCeiling({ ...limit, context: UNKNOWN_WINDOW }, settings.buffer)
      const window = limit.input || limit.context
      // The verbatim part gets what the effective share of the threshold leaves after the fixed part of every request
      // and the most the summary may take: its output limit, within the reserve the threshold keeps free.
      const base = transcript(context, [])
      const overhead = estimateRequest({ system: base.system, tools: context.tools.definitions, messages: [] })
      const summaryRoom = Math.min(
        limit.output > 0 ? limit.output : SUMMARY_OUTPUT_MAX,
        SUMMARY_OUTPUT_MAX,
        (window > 0 ? window : UNKNOWN_WINDOW) - cap,
        settings.summaryMaxTokens ?? Number.POSITIVE_INFINITY,
      )
      const room = Math.floor(cap * EFFECTIVE_SHARE) - overhead - summaryRoom
      const estimate = trigger.reason === "manual" ? undefined : trigger.estimate
      const measured = trigger.reason === "auto" ? measure(context, observed, estimate) : undefined
      if (trigger.reason === "auto" && (!settings.auto || measured === undefined || measured < ceiling)) {
        yield* observe(context, settings, ceiling, measured, room)
        return { status: "skipped" }
      }
      const fit: Fit = {
        window,
        source: windowSource({
          providerID: context.model.ref.providerID,
          modelID: context.model.ref.id,
          declared,
          learned: learned || undefined,
          configured: (yield* config.entries()).some(
            (entry) =>
              entry.type === "document" &&
              entry.info.providers?.[context.model.ref.providerID]?.models?.[context.model.ref.id]?.limit !== undefined,
          ),
        }),
        cap,
        overhead,
        room,
        size: measured ?? estimateContext(context, observed?.ratio, estimate),
        providerID: context.model.ref.providerID,
        modelID: context.model.ref.id,
      }
      // Only an automatic compaction may adopt a summary prepared in the background.
      if (trigger.reason !== "auto") yield* dropDraft(context.session.id)
      const session = yield* store.get(context.session.id)
      const request = (yield* store
        .messages({ sessionID: context.session.id, type: "user", limit: 1 })
        .pipe(Effect.orDie)).at(0)?.id
      if (trigger.reason !== "manual" && guardPaused(guardFromMetadata(session?.metadata), request))
        return {
          status: "failed",
          error: {
            type: "compaction.unavailable",
            message:
              "Automatic compaction paused after two ineffective checkpoints. Send a new message or run /compact.",
          },
        }
      const keep = tailBudget(cap, settings.keep)
      // The provider just rejected this context, so the estimate ran low; the first attempt already aims below it.
      const budget = trigger.reason === "overflow" ? Math.min(cap, Math.floor(fit.size * SHRINK_STEPS[0])) : cap

      const decision = yield* hooks.run({
        event: "PreCompact",
        session_id: context.session.id,
        matcher: trigger.reason === "manual" ? "manual" : "auto",
      })
      if (!decision.continue || decision.decision === "deny")
        return yield* publish(trigger, {
          error: { type: "unknown", message: decision.reason ?? "Compaction denied by hook" },
        })
      const selected = yield* Effect.result(summaryContext(context))
      if (Result.isFailure(selected)) return yield* publish(trigger, selected.failure)
      const summary = { ...trigger, context: selected.success }
      const compaction =
        context.model.compaction?.type === "native"
          ? compactNatively(trigger, budget, keep, settings.keepTurns)
          : summarize(
              summary,
              Math.min(budget, calculateCeiling(summary.context.model.limit, settings.buffer)),
              keep,
              settings.keepTurns,
              requestBudget(cap, keep),
              fit,
            )
      const deadline = AuxDeadline.deadlineMs(
        "compaction",
        Config.latestExperimental(yield* config.entries(), "aux_timeout"),
      )
      return yield* compaction.pipe(
        deadline === undefined
          ? (effect) => effect
          : Effect.timeoutOrElse({
              duration: Duration.millis(deadline),
              orElse: () =>
                Effect.gen(function* () {
                  const message = AuxDeadline.message("compaction", deadline)
                  yield* guards.record({
                    sessionID: context.session.id,
                    guard: "aux",
                    action: "stop",
                    subject: "compaction",
                    detail: message,
                  })
                  return yield* Effect.fail<Failure>({ error: { type: "compaction.timeout", message } })
                }),
            }),
        Effect.matchEffect({
          onSuccess: (result) => publish(trigger, result, ceiling, request),
          onFailure: (failure) => publish(trigger, failure),
        }),
      )
    })

    /** The context size an automatic check compares with the threshold; undefined when it must not measure yet. */
    const measure = (
      context: SessionContext.Loaded,
      observed: ModelLimit.Observed | undefined,
      estimate?: PromptEstimate,
    ) => {
      const messages = context.messages
      // A compaction just completed; let the runner rebuild the request from it first.
      const last = messages.at(-1)
      if (last?.type === "compaction" && last.status === "completed") return undefined
      // An encrypted native window estimates as nothing, so wait for a response to measure it.
      const measured = messages.findLastIndex((message) => hasMeasuredPrompt(message, context.model.ref))
      if (measured < messages.findLastIndex(SessionProviderContext.isCheckpoint)) return undefined
      return estimateContext(context, observed?.ratio, estimate)
    }

    /** The context the summary is written in: the S2 transformations model when one is configured. */
    const summaryContext = Effect.fnUntraced(function* (
      context: SessionContext.Loaded,
    ): Effect.fn.Return<SessionContext.Loaded, Failure> {
      const settings = yield* Effect.result(intelligence.read())
      if (Result.isFailure(settings))
        return yield* Effect.fail<Failure>({
          error: {
            type: "compaction.failed",
            message: `Unable to read S2 transformations settings: ${settings.failure.message}`,
          },
        })
      if (context.model.compaction?.type === "native") return context
      // Redcode's explicit S2 transformations model keeps precedence over the optional compaction-agent model.
      const fast = settings.success.fast ?? (yield* agents.get(Agent.ID.make("compaction")))?.model
      if (!fast) return context
      const resolved = yield* Effect.result(
        models.resolve({ ...context.session, model: fast }, modelsCatalog.available),
      )
      if (Result.isFailure(resolved) && !settings.success.fast) return context
      if (Result.isFailure(resolved))
        return yield* Effect.fail<Failure>({
          error: {
            type: "compaction.failed",
            message: `S2 transformations model is unavailable: ${resolved.failure.message}`,
          },
        })
      return { ...context, model: resolved.success }
    })

    /** Below the threshold, or with automatic compaction off: keep the wrap-up reminder current and maybe prepare. */
    const observe = Effect.fnUntraced(function* (
      context: SessionContext.Loaded,
      settings: Settings,
      ceiling: number,
      size: number | undefined,
      room: number,
    ) {
      const sessionID = context.session.id
      const draft = drafts.get(sessionID)
      if (draft && draft.key !== fingerprint(context, draft.count)) yield* dropDraft(sessionID)
      pressed.delete(sessionID)
      if (size === undefined) return
      const pressing = wrapUpDue({ used: size, ceiling })
      // A turn limit decides the verbatim part by exchanges, which a draft's older boundary cannot follow as the
      // conversation grows, so preparation keeps to the token-sized tail.
      const preparing = shouldPrepare({
        enabled:
          settings.auto &&
          settings.background === true &&
          settings.keepTurns === undefined &&
          context.model.compaction?.type !== "native",
        preparing: drafts.has(sessionID),
        estimate: size,
        ceiling,
      })
      if (!pressing && !preparing) return
      const held = !settings.auto || (yield* paused(sessionID))
      if (pressing && held) pressed.add(sessionID)
      if (preparing && !held) yield* startDraft(context, settings, ceiling, room)
    })

    const paused = Effect.fnUntraced(function* (sessionID: SessionContext.Loaded["session"]["id"]) {
      const session = yield* store.get(sessionID)
      const request = (yield* store.messages({ sessionID, type: "user", limit: 1 }).pipe(Effect.orDie)).at(0)?.id
      return guardPaused(guardFromMetadata(session?.metadata), request)
    })

    /**
     * Writes the summary the next automatic compaction would, beside the running step and without publishing
     * anything durable but its usage: no compaction message, no checkpoint and no instruction epoch change. Only
     * `summarize` commits it, at a step boundary and while the history it covers is unchanged, so checkpoints keep a
     * single writer.
     */
    const startDraft = Effect.fnUntraced(function* (
      context: SessionContext.Loaded,
      settings: Settings,
      ceiling: number,
      room: number,
    ) {
      const split = splitConversation(
        VaultRestricted.withholdMessages(
          SessionToolOutputPrune.apply(context.messages, context.prune, context.tools),
          VaultRestricted.excluded(context.session.metadata),
        ),
        tailBudget(ceiling, settings.keep),
        settings.keepTurns,
        undefined,
        room,
      )
      if (!split || split.older.length === 0) return
      const deadline = AuxDeadline.deadlineMs(
        "compaction",
        Config.latestExperimental(yield* config.entries(), "aux_timeout"),
      )
      const fiber = yield* Effect.gen(function* () {
        const selected = yield* summaryContext(context)
        const budget = Math.min(ceiling, calculateCeiling(selected.model.limit, settings.buffer))
        const previous = previousCompaction(context.messages)
        const prompt = buildPrompt(previous !== undefined, previous?.summary.includes(LEGACY_HEADING) ?? false)
        const prepared = yield* prepare(selected, split.older, budget)
        // A hook that supplies the summary itself answers when the compaction commits instead.
        if (prepared.event.result !== undefined) return undefined
        const target = budget - Token.estimate(prompt) - Token.estimate(NUDGE)
        const request =
          estimateRequest(prepared.request) <= target
            ? prepared.request
            : flattenAndDropOldest(prepared.request, selected, target)
        if (!request) return undefined
        const reply = yield* stream(
          selected,
          LLMRequest.update(request, { messages: [...request.messages, Message.user(prompt)] }),
          prepared.options,
          true,
        )
        return validSummary(reply.text) ? reply : undefined
      }).pipe(
        Effect.orElseSucceed(() => undefined),
        deadline === undefined
          ? (effect) => effect
          : Effect.timeoutOrElse({ duration: Duration.millis(deadline), orElse: () => Effect.succeed(undefined) }),
        Effect.withSpan("SessionCompaction.prepareBackground", {
          attributes: { sessionID: context.session.id, messages: split.older.length },
        }),
        Effect.forkIn(scope),
      )
      drafts.set(context.session.id, {
        key: fingerprint(context, split.older.length),
        count: split.older.length,
        fiber,
      })
    })

    // The interruption runs on its own, so dropping a draft never holds up the step boundary that drops it.
    const dropDraft = (sessionID: SessionContext.Loaded["session"]["id"]) =>
      Effect.suspend(() => {
        const draft = drafts.get(sessionID)
        drafts.delete(sessionID)
        return draft ? Fiber.interrupt(draft.fiber).pipe(Effect.forkIn(scope), Effect.asVoid) : Effect.void
      })

    /**
     * Takes the Session's prepared summary when it covers exactly the start of this history. Messages added since it
     * began stay verbatim beside it, unless they have more than doubled the kept tail, which would leave the context
     * too full; the summary is then written again from the current history.
     */
    const adopt = Effect.fnUntraced(function* (
      context: SessionContext.Loaded,
      messages: ReadonlyArray<SessionMessage.Info>,
      keep: number,
      preserve: number,
    ) {
      const draft = drafts.get(context.session.id)
      if (!draft) return undefined
      drafts.delete(context.session.id)
      if (draft.key !== fingerprint(context, draft.count))
        return yield* Fiber.interrupt(draft.fiber).pipe(Effect.forkIn(scope), Effect.as(undefined))
      const exit = yield* Fiber.await(draft.fiber).pipe(
        Effect.onInterrupt(() => Fiber.interrupt(draft.fiber)),
        Effect.withSpan("SessionCompaction.awaitBackground", {
          attributes: { sessionID: context.session.id, messages: draft.count },
        }),
      )
      if (Exit.isFailure(exit) || exit.value === undefined) return undefined
      const recent = recentOf(messages.slice(draft.count), preserve)
      if (Token.estimate(recent) > 2 * keep) return undefined
      return { reply: exit.value, split: { older: messages.slice(0, draft.count), recent } }
    })

    /**
     *   first:  [E1 … E8][E9 E10]                  →  [S1 + "E9 E10"]
     *   again:  [S1 + "E9 E10"][E11 … E18][E19]    →  [S2 + "E19"]      S2 covers S1, E9 E10, and E11–E18
     *
     * The model is sent the older part, then the summary prompt:
     *
     *   [system][S1 + "E9 E10"][E11 … E18][prompt]    plus one nudge if the reply skips the template
     *
     * Later requests open with the checkpoint as one user message:
     *
     *   <conversation-checkpoint>
     *     <summary>S2</summary>
     *     <recent-context>E19</recent-context>
     *   </conversation-checkpoint>
     *   [new messages…]
     *
     * E = one exchange: a user message and the replies to it. S = a summary. [S + "…"] = one checkpoint: a summary
     * plus the newest `keep` tokens of messages, saved as text.
     */
    const summarize = Effect.fnUntraced(function* (
      trigger: Trigger,
      budget: number,
      keep: number,
      turns: number | undefined,
      preserve: number,
      fit: Fit,
    ): Effect.fn.Return<Result, Failure> {
      const context = trigger.context
      // A restricted message reaches the summarizer, the anchors and the recent context only as its placeholder.
      const messages = VaultRestricted.withholdMessages(
        SessionToolOutputPrune.apply(context.messages, context.prune, context.tools),
        VaultRestricted.excluded(context.session.metadata),
      )
      const drafted = trigger.reason === "auto" ? yield* adopt(context, messages, keep, preserve) : undefined
      const split = drafted?.split ?? splitConversation(messages, keep, turns, preserve, fit.room)
      if (!split) return yield* Effect.fail(NOTHING_TO_COMPACT)
      // What stays verbatim already fills the window: no summary can help, so none is requested, nothing is committed,
      // and the session ends its turn with the one message that says so.
      const unfit = (remaining: number) =>
        Effect.fail<Failure>({ error: { type: "compaction.unavailable", message: unfitMessage(fit, remaining) } })
      const floor = fit.overhead + Token.estimate(split.recent)
      if (fit.window > 0 && floor >= fit.cap) return yield* unfit(floor)

      const previous = previousCompaction(context.messages)
      const generated = drafted
        ? yield* commitDraft(context, drafted.reply, split.recent)
        : yield* generate(trigger, split, previous, budget)
      const result = generated.result
      // Explicit hook results own their format. Generated checkpoints must retain the full template.
      if (!generated.hooked && !validSummary(result.text))
        return yield* Effect.fail<Failure>({
          error: {
            type: "compaction.failed",
            message: "Compaction summary is incomplete or does not match the required template",
          },
        })
      const screened = generated.hooked ? result : yield* screen(context, result, budget)
      // The summarizer never saw a secret, but the checkpoint is durable, so what it or a hook wrote is redacted too.
      const text = Redact.redact(
        generated.hooked
          ? result.text
          : [stripAnchors(screened.text), buildAnchors(split.older, previous?.summary)].filter(Boolean).join("\n\n"),
      )
      const source = split.older.reduce(
        (total, message) =>
          total +
          Token.estimate(
            message.type === "compaction" && message.status === "completed"
              ? `${message.summary}\n${message.recent}`
              : messageToText(message),
          ),
        0,
      )
      const checkpoint = yield* withDurableState(context, { ...screened, text })
      if (
        trigger.reason !== "manual" &&
        !generated.hooked &&
        source >= 256 &&
        Token.estimate(checkpoint.text) >= source
      )
        return yield* Effect.fail<Failure>({
          error: { type: "compaction.failed", message: "Compaction summary did not reduce the conversation" },
        })
      // The summary itself can push the checkpoint over the threshold; one that does would only trigger the next check.
      const after = fit.overhead + Token.estimate(checkpoint.text) + Token.estimate(split.recent)
      if (fit.window > 0 && !generated.hooked && after >= fit.cap) return yield* unfit(after)
      return checkpoint
    })

    /**
     * S1 reads the checkpoint the summarizer wrote, redacted and on its own. One it reads as stating restricted
     * content is rewritten once without it. A rewrite that fails, or that S1 flags again, falls back to the pattern
     * redaction `summarize` always applies; an unavailable or unsure review neither approves nor blocks.
     */
    const screen = Effect.fnUntraced(function* (context: SessionContext.Loaded, result: Result, budget: number) {
      const sessionID = context.session.id
      const review = (text: string, attempt: number) =>
        evaluator.evaluate(IntelligenceClassification.checkpointEvaluation({ sessionID, text, attempt })).pipe(
          Effect.orElseSucceed(() => undefined),
          Effect.map((evaluation) => IntelligenceClassification.restricted(evaluation)),
        )
      if ((yield* review(stripAnchors(result.text), 0)) !== "flagged") return result
      const repaired = yield* repair(context, stripAnchors(result.text), budget).pipe(
        Effect.orElseSucceed(() => undefined),
      )
      if (!repaired) return result
      if ((yield* review(repaired.text, 1)) === "flagged")
        yield* Effect.logWarning(
          "Compaction checkpoint flagged again after its rewrite; keeping the redacted rewrite",
          {
            sessionID,
          },
        )
      return { ...result, text: repaired.text, providerState: repaired.providerState }
    })

    /** One rewrite of a flagged checkpoint from the checkpoint alone; its usage joins the compaction's total. */
    const repair = Effect.fnUntraced(function* (context: SessionContext.Loaded, text: string, budget: number) {
      const prepared = yield* prepare(context, [], budget)
      if (prepared.event.result !== undefined) return undefined
      const reply = yield* stream(
        context,
        LLMRequest.update(prepared.request, {
          messages: [...prepared.request.messages, Message.user(repairPrompt(text))],
        }),
        prepared.options,
        true,
      )
      if (reply.usage) tally(context.session.id, reply.usage)
      return validSummary(reply.text) ? reply : undefined
    })

    const generate = Effect.fnUntraced(function* (
      trigger: Trigger,
      split: { readonly older: ReadonlyArray<SessionMessage.Info>; readonly recent: string },
      previous: SessionMessage.CompactionCompleted | undefined,
      budget: number,
    ) {
      const context = trigger.context
      const prompt = buildPrompt(
        previous !== undefined,
        previous?.summary.includes(LEGACY_HEADING) ?? false,
        trigger.reason === "manual" && trigger.focus !== undefined ? Redact.redact(trigger.focus) : undefined,
      )
      const prepared = yield* prepare(context, split.older, budget)

      // Hooks saw the request without the summary prompt, so it is appended here. A reply that ignores the
      // template gets one reminder before it counts as a failure.
      const send = (request: LLMRequest) =>
        Effect.gen(function* () {
          const prompted = LLMRequest.update(request, { messages: [...request.messages, Message.user(prompt)] })
          const reply = yield* stream(context, prompted, prepared.options)
          if (validSummary(reply.text)) return { ...reply, recent: split.recent }

          const nudged = LLMRequest.update(prompted, { messages: [...prompted.messages, Message.user(NUDGE)] })
          const retry = yield* stream(context, nudged, prepared.options)
          if (validSummary(retry.text)) return { ...retry, recent: split.recent }
          return yield* Effect.fail<Failure>({
            error: {
              type: "compaction.failed",
              message: retry.text.trim()
                ? "Compaction summary is incomplete or does not match the required template"
                : "Compaction produced no summary",
            },
          })
        })

      const overhead = Token.estimate(prompt) + Token.estimate(NUDGE)
      const result = yield* deliver(trigger, prepared, split.recent, budget - overhead, send)
      return { result, hooked: prepared.event.result !== undefined }
    })

    /** A prepared summary opens the compaction message as `deliver` would, and its usage joins the total shown. */
    const commitDraft = (context: SessionContext.Loaded, reply: Streamed, recent: string) =>
      bus.publish(SessionEvent.Compaction.Started, { sessionID: context.session.id, reason: "auto", recent }).pipe(
        Effect.map(() => {
          if (reply.usage) tally(context.session.id, reply.usage)
          const result: Result = { text: reply.text, providerState: reply.providerState, recent }
          return { result, hooked: false }
        }),
      )

    /**
     *   endpoint:  [window]                      →  [U U][item]    the provider picks which messages to keep
     *   trigger:   [window][compaction_trigger]  →  [item]
     *                                            →  [U U][item]    we add the newest user messages within `keep`
     *
     * Later requests open with that replacement window in place of the history it covers:
     *
     *   [U U][item][new messages…]
     *
     * window = the previous compaction and everything since. item = one encrypted compaction item, which only
     * replays on the endpoint that made it. U = a user message as typed.
     */
    const compactNatively = Effect.fnUntraced(function* (
      trigger: Trigger,
      budget: number,
      keep: number,
      turns?: number,
    ): Effect.fn.Return<Result, Failure> {
      const context = trigger.context
      // The readable repository snapshot on a native checkpoint is not new conversation to compact.
      if (!context.messages.some((message) => !SessionProviderContext.isCheckpoint(message) && messageToText(message)))
        return yield* Effect.fail(NOTHING_TO_COMPACT)
      const unsupported = (message: string) =>
        Effect.fail<Failure>({ error: { type: "provider.unsupported-operation", message } })
      const prepared = yield* prepare(context, context.messages, budget, "session")

      // History is selected before request hooks, so a hook that reroutes the request cannot be honored here.
      const provenance = SessionProviderContext.provenance(context.model)
      if (!provenance) return yield* unsupported("Provider compaction requires a stable, configured endpoint")
      const routed = SessionProviderContext.provenance({ model: prepared.request.model, ref: context.model.ref })
      if (!SessionProviderContext.compatible(provenance, routed)) {
        return yield* unsupported(
          "Provider compaction requires the endpoint in provider/model settings, not a model.request rewrite",
        )
      }

      const toResult = (window: ReadonlyArray<Message>, usage: Usage | undefined) =>
        spend(context.session.id, usage && SessionUsage.record(usage, context.model, prepared.request)).pipe(
          Effect.as<Result>({
            text: "",
            recent: "",
            providerContext: SessionProviderContext.encode(provenance, window),
          }),
        )

      const send = (request: LLMRequest) => {
        if (LLMClient.canCompact(request, { mechanism: "trigger" })) {
          return Effect.gen(function* () {
            const history = yield* SessionHistory.load(db, context.session.id, "local").pipe(Effect.orDie)
            const retained = VaultRestricted.withholdRequest(
              redactMessages(recentUserMessages(history, context.model, keep, turns)),
              VaultRestricted.excluded(context.session.metadata),
            )
            const response = yield* llm.compact(request, { ...prepared.options, mechanism: "trigger" })
            return yield* toResult([...retained, Message.assistant(response.checkpoint)], response.usage)
          })
        }
        if (LLMClient.canCompact(request)) {
          return llm
            .compact(request, { mechanism: "endpoint", http: prepared.options.http })
            .pipe(Effect.flatMap((response) => toResult(response.replacement, response.usage)))
        }
        return unsupported(`Native compaction is not supported for ${request.model.provider}/${request.model.route.id}`)
      }

      return yield* deliver(trigger, prepared, "", budget, send).pipe(
        Effect.flatMap((result) => withDurableState(context, result)),
      )
    })

    /**
     * Sends the request as-is if it is estimated to fit `target`, and as text otherwise (see `flattenAndDropOldest`).
     * Limits and estimates can be wrong, so until the provider rejects something as too long, a request that cannot
     * be made to fit is sent whole: unchanged, or as text once its media has to go. A "too long" rejection means the
     * estimate ran low, so the next attempts aim at 70%, 50%, then 35% of the first rejected request's estimate, and a
     * rejection after those gives up. From then on, a newest exchange too large for the target alone, such as a huge
     * pasted request, is sent as its head and tail rather than failing the checkpoint. A "payload too large" rejection
     * is about bytes, which inline media almost always accounts for, so one on the unchanged request resends it as
     * text, which carries no media, without counting; one on text counts as "too long". Other provider errors resend the same request under the session's retry policy. A
     * `Failure` from `send` is a reply that cannot be used, and is never retried.
     */
    const deliver = Effect.fnUntraced(function* (
      trigger: Trigger,
      prepared: Prepared,
      recent: string,
      target: number,
      send: (request: LLMRequest) => Effect.Effect<Result, AIError | Failure>,
    ): Effect.fn.Return<Result, Failure> {
      const context = trigger.context
      // The runner opened the manual compaction's message when it delivered the `/compact` item.
      if (trigger.reason !== "manual") {
        yield* bus.publish(SessionEvent.Compaction.Started, { sessionID: context.session.id, reason: "auto", recent })
      }
      if (prepared.event.result) return yield* fromHook(context, prepared.event.result, recent)

      const policy = yield* SessionRunnerRetry.policy(context.session.id)
      let rejections = 0
      let rejected: number | undefined
      let asText = false

      while (true) {
        const fits = !asText && estimateRequest(prepared.request) <= target
        const request = fits
          ? prepared.request
          : (flattenAndDropOldest(prepared.request, context, target, rejections > 0) ??
            (rejections > 0
              ? undefined
              : asText
                ? flattenAndDropOldest(prepared.request, context, Number.POSITIVE_INFINITY)
                : prepared.request))
        if (!request) {
          return yield* Effect.fail<Failure>({
            error: {
              type: "compaction.failed",
              message:
                "The compaction request cannot be reduced further without losing the latest exchange or checkpoint",
            },
          })
        }

        const attempt = yield* Effect.result(send(request))
        if (Result.isSuccess(attempt)) return attempt.success
        const cause = attempt.failure
        if (!(cause instanceof AIError)) return yield* Effect.fail(cause)
        const error = toSessionError(cause)
        const tooLarge = cause.reason._tag === "InvalidRequest" && cause.reason.classification === "payload-too-large"

        if (tooLarge && request === prepared.request) {
          asText = true
          continue
        }

        if (tooLarge || isContextOverflowFailure(cause)) {
          const step = SHRINK_STEPS[rejections]
          if (step === undefined) return yield* Effect.fail<Failure>({ error })
          rejected ??= estimateRequest(request)
          // A request sent whole because no exchange boundary could fit the target was over it already; its
          // rejection unlocks eliding to that target, never a higher one.
          target = Math.min(target, Math.floor(rejected * step))
          rejections++
          continue
        }

        const decision = yield* policy({
          cause,
          error,
          agent: context.agent.id,
          model: context.model.ref,
          hook: prepared.retry,
          retry: SessionRunnerRetry.isRetryable(cause),
        })
        if (!decision.retry) return yield* Effect.fail<Failure>({ error: decision.error ?? error })
        yield* Effect.sleep(decision.delay)
      }
    })

    /**
     * History that has to change is sent as text rather than as edited messages: `[previous compaction][transcript]`,
     * the conversation since that compaction as one text message. A previous summary always stays in front, while
     * its verbatim recent part becomes the oldest transcript entry; a previous native window stays exactly as the
     * provider made it. The transcript leaves out reasoning, media, and instruction updates, and cuts long tool
     * outputs. Only if it still does not fit are whole exchanges dropped, oldest first. When even the newest exchange
     * does not fit, `elide` keeps its head and tail around a `[middle elided: N tokens]` marker; otherwise, and when
     * not even a marker fits, the result is undefined.
     */
    const flattenAndDropOldest = (
      request: LLMRequest,
      context: SessionContext.Loaded,
      target: number,
      elide = false,
    ) => {
      const previous = previousCompaction(context.messages)
      const end =
        request.messages.findLastIndex(
          (message) =>
            (previous !== undefined && message.id === previous.id) ||
            message.content.some((part) => part.type === "compaction"),
        ) + 1
      const summary = previous !== undefined && !SessionProviderContext.isCheckpoint(previous) ? previous : undefined
      // TODO: Read the previous summary from the hooked request once it no longer merges summary and recent into one
      // message. Until then it is rebuilt from storage, which drops a compaction hook's edits to that message.
      const lead = summary
        ? toLLMMessages([{ ...summary, recent: "" }], context.model.ref)
        : request.messages.slice(0, end)

      // A user message and everything after it, up to the next one, is one exchange: kept or dropped whole.
      const exchanges = request.messages.slice(end).reduce<string[]>(
        (groups, message) => {
          const text = flattenMessage(message)
          if (!text) return groups
          if (message.role === "user" || groups.length === 0) groups.push(text)
          else groups[groups.length - 1] += `\n${text}`
          return groups
        },
        summary?.recent ? [Redact.redact(summary.recent)] : [],
      )

      const note = (omitted: number) =>
        omitted ? `[${omitted} older ${omitted === 1 ? "exchange" : "exchanges"} omitted]\n\n` : ""
      // Room for the longest possible note is set aside before choosing what to keep.
      const room =
        target -
        estimateRequest({ system: request.system, tools: request.tools, messages: lead }) -
        Token.estimate(note(exchanges.length))
      const kept = exchanges.slice(oldestToDrop(exchanges, (text) => Token.estimate(text) + 1, room))
      if (kept.length > 0)
        return LLMRequest.update(request, {
          messages: [...lead, Message.user(note(exchanges.length - kept.length) + kept.join("\n\n"))],
        })
      const newest = exchanges.at(-1)
      if (!elide || newest === undefined || room <= ELISION_MARKER_TOKENS) return undefined
      return LLMRequest.update(request, {
        messages: [
          ...lead,
          Message.user(note(exchanges.length - 1) + elideMiddle(newest, room - ELISION_MARKER_TOKENS)),
        ],
      })
    }

    /** `background` streams a prepared summary: no deltas reach the timeline and its usage is recorded but not tallied. */
    const stream = (
      context: SessionContext.Loaded,
      request: LLMRequest,
      options: StreamOptions,
      background = false,
    ) => {
      const sessionID = context.session.id
      const metadataKey = context.model.model.route.providerMetadataKey ?? context.model.model.provider
      const unusable = (error: SessionError.Error) => Effect.fail<Failure>({ error })

      return llm.stream(request, options).pipe(
        Stream.runFoldEffect(
          (): Streamed => ({ text: "" }),
          (streamed, event): Effect.Effect<Streamed, AIError | Failure> => {
            if (LLMEvent.is.providerError(event)) {
              if (event.classification === undefined)
                return unusable({ type: "provider.error", message: event.message })
              return Effect.fail(
                new AIError({
                  reason: new InvalidRequestError({ message: event.message, classification: event.classification }),
                }),
              )
            }

            if (LLMEvent.is.textDelta(event)) {
              const next = { ...streamed, text: streamed.text + event.text }
              if (background) return Effect.succeed(next)
              return bus.publish(SessionEvent.Compaction.Delta, { sessionID, text: event.text }).pipe(Effect.as(next))
            }

            if (LLMEvent.is.stepFinish(event)) {
              const usage = SessionUsage.record(event.usage, context.model, request)
              return spend(sessionID, usage, background).pipe(
                Effect.as({
                  ...streamed,
                  providerState: event.providerMetadata?.[metadataKey],
                  usage: streamed.usage ? SessionUsage.add(streamed.usage, usage) : usage,
                }),
              )
            }

            if (!LLMEvent.is.finish(event)) return Effect.succeed(streamed)
            switch (event.reason.normalized) {
              case "unknown":
                return Effect.fail(
                  new AIError({
                    reason: new InvalidProviderOutputError({
                      message: "The provider response ended with an unknown finish reason.",
                      classification: "incomplete-stream",
                    }),
                  }),
                )
              case "error":
                return Effect.fail(
                  new AIError({ reason: new UnknownProviderError({ message: "Compaction generation failed" }) }),
                )
              case "length":
                // A provider may stop at its output limit after completing a usable checkpoint.
                // The structural check in summarize still rejects a cut-off response.
                return streamed.text.trim()
                  ? Effect.succeed(streamed)
                  : unusable({ type: "compaction.failed", message: "Compaction produced no summary" })
              case "content-filter":
                return unusable(contentFilterError("Compaction summary was blocked by the provider", event.reason))
              default:
                return Effect.succeed(streamed)
            }
          },
        ),
      )
    }

    /**
     * The conversation as the runner would send it, after request hooks.
     *
     * The output limit leaves room for `budget`, the most `deliver` sends. The request prepared here can be larger
     * when the conversation overshot the threshold, and is only shrunk to fit after hooks have seen it, so sizing the
     * output to it would leave next to no room. A prompt the estimate undersells is rejected and shrunk like any
     * other.
     */
    const prepare = (
      context: SessionContext.Loaded,
      messages: ReadonlyArray<SessionMessage.Info>,
      budget: number,
      webSocket?: "session",
    ) => {
      const base = transcript(context, messages)
      return requests.compaction({
        session: context.session,
        agent: context.agent.id,
        model: context.model,
        tools: context.tools,
        toolChoice: "none",
        system: base.system,
        messages: redactMessages(base.messages),
        webSocket,
        inputTokens: { measured: budget, estimated: 0 },
        compactionMaxTokens: state.get().summaryMaxTokens,
      })
    }

    /** A request hook supplied the summary itself, so no model call happens. */
    const fromHook = (context: SessionContext.Loaded, supplied: SessionCompactionResult, recent: string) => {
      const usage = supplied.tokens && SessionUsage.estimate(supplied.tokens, context.model)
      return spend(context.session.id, usage).pipe(
        Effect.as<Result>({
          text: supplied.summary,
          recent,
          providerState: supplied.providerState,
          metadata: supplied.metadata,
        }),
      )
    }

    /**
     * Each model call records usage as soon as it finishes, including failed and interrupted compactions. The
     * compaction's message shows the total across all of its calls. A session never runs two compactions at once.
     */
    const spent = new Map<SessionContext.Loaded["session"]["id"], SessionUsage.Recorded>()
    const tally = (sessionID: SessionContext.Loaded["session"]["id"], usage: SessionUsage.Recorded) => {
      const total = spent.get(sessionID)
      spent.set(sessionID, total ? SessionUsage.add(total, usage) : usage)
    }
    /** Usage for a summary prepared in the background is recorded at once but joins a compaction's total only when committed. */
    const spend = (
      sessionID: SessionContext.Loaded["session"]["id"],
      usage: SessionUsage.Recorded | undefined,
      prepared = false,
    ) =>
      Effect.gen(function* () {
        if (!usage) return
        if (!prepared) tally(sessionID, usage)
        yield* bus.publish(SessionEvent.UsageRecorded, { sessionID, source: "compaction", ...usage })
      })

    const withDurableState = Effect.fnUntraced(function* (context: SessionContext.Loaded, result: Result) {
      const snapshot = yield* SessionRepositoryStatus.capture(git, context.session.location.directory)
      const children = yield* store.list({ parentID: context.session.id, archived: "exclude", limit: 20 })
      const lineage = children.length
        ? `<subagent-sessions>\nExisting child session IDs for follow-up. Check their current status before starting replacement work.\n${children.map((child) => child.id).join("\n")}\n</subagent-sessions>`
        : ""
      const tasks = (yield* todos.get(context.session.id))
        .filter((item) => item.id && ["in_progress", "blocked", "pending"].includes(item.status))
        .slice(0, 12)
        .map((item) => `Task ${item.id} (${item.status})`)
      const reviews = (yield* designs.list(context.session.id).pipe(Effect.orElseSucceed(() => [])))
        .filter((design) => !design.ended && design.revision)
        .slice(0, 4)
        .map(
          (design) =>
            `Design ${design.id}, revision ${design.revision} (${design.notes?.filter((note) => note.status === "open").length ?? 0} open notes)`,
        )
      const waits = (yield* db
        .select({ id: MonitorTable.id })
        .from(MonitorTable)
        .where(
          and(
            eq(MonitorTable.session_id, context.session.id),
            sql`json_extract(${MonitorTable.data}, '$.status') = 'running'`,
          ),
        )
        .limit(8)
        .all()
        .pipe(Effect.orDie)).map(({ id }) => `Monitor ${id} (running at checkpoint)`)
      const work =
        tasks.length || reviews.length || waits.length
          ? Redact.redact(
              `<active-work>\nDurable records at compaction. Read current status before resuming any work.\n${[...tasks, ...reviews, ...waits].join("\n")}\n</active-work>`,
            )
          : ""
      if (!snapshot && !lineage && !work) return result
      const supplements = [snapshot ? `<repository-status>\n${snapshot}\n</repository-status>` : "", lineage, work]
      return {
        ...result,
        text: [result.text, snapshot, lineage, work].filter(Boolean).join("\n\n"),
        ...(result.providerContext
          ? {
              providerContext: SessionProviderContext.encode(result.providerContext.provenance, [
                ...SessionProviderContext.decode(result.providerContext),
                Message.make({ role: "user", content: supplements.filter(Boolean).join("\n\n") }),
              ]),
            }
          : {}),
      }
    })

    const publish = Effect.fnUntraced(function* (
      trigger: Trigger,
      outcome: Result | Failure,
      ceiling?: number,
      request?: string,
    ): Effect.fn.Return<Outcome> {
      const context = trigger.context
      const sessionID = context.session.id
      const reason = trigger.reason === "manual" ? "manual" : "auto"
      const usage = spent.get(sessionID)

      if ("error" in outcome) {
        yield* bus.publish(SessionEvent.Compaction.Failed, {
          sessionID,
          reason,
          inputID: trigger.reason === "manual" ? trigger.inputID : undefined,
          error: outcome.error,
          ...usage,
        })
        return { status: "failed", error: outcome.error }
      }

      yield* bus.publish(
        SessionEvent.Compaction.Ended,
        {
          sessionID,
          reason,
          model: context.model.ref,
          providerState: outcome.providerState,
          providerContext: outcome.providerContext,
          text: outcome.text,
          recent: outcome.recent,
          ...usage,
        },
        { metadata: outcome.metadata },
      )
      pressed.delete(sessionID)
      const session = yield* store.get(sessionID)
      const metadata = { ...session?.metadata }
      if (trigger.reason === "manual") {
        if (metadata.compaction !== undefined) {
          delete metadata.compaction
          yield* bus.publish(SessionEvent.MetadataUpdated, { sessionID, metadata })
        }
      } else if (!outcome.providerContext && ceiling !== undefined && Number.isFinite(ceiling)) {
        const base = transcript(context, [])
        const after =
          estimateRequest({ system: base.system, tools: context.tools.definitions, messages: [] }) +
          Token.estimate(outcome.text) +
          Token.estimate(outcome.recent)
        const next = nextGuard(guardFromMetadata(metadata), request, after, ceiling)
        if (next.ineffective > 0 || metadata.compaction !== undefined) {
          if (next.ineffective === 0) delete metadata.compaction
          else
            metadata.compaction = {
              ...(next.request ? { request: next.request } : {}),
              ineffective: next.ineffective,
              ...(next.paused === undefined ? {} : { paused: { after: next.paused, at: Date.now() } }),
            }
          yield* bus.publish(SessionEvent.MetadataUpdated, { sessionID, metadata })
        }
      }
      return { status: "completed" }
    })

    return Service.of({
      transform: state.transform,
      reload: state.reload,
      // A manual compaction settles through its `/compact` inbox item, which the runner owns.
      compact: (trigger) =>
        compact(trigger).pipe(
          Effect.onInterrupt(() =>
            trigger.reason === "manual"
              ? Effect.void
              : publish(trigger, { error: { type: "compaction.interrupted", message: "Compaction was interrupted" } }),
          ),
          Effect.ensuring(Effect.sync(() => spent.delete(trigger.context.session.id))),
        ),
      discard: dropDraft,
      // The completed compaction that frees room also moves the instruction epoch, so the reminder then drops out
      // of the new baseline. It renders as a chronological update when it becomes due and silently when it lapses.
      wrapUp: (sessionID) =>
        Instructions.make({
          key: WRAP_UP_KEY,
          codec: Schema.toCodecJson(Schema.String),
          read: Effect.sync(() => (pressed.has(sessionID) ? WRAP_UP : Instructions.removed)),
          render: { initial: (text) => text, changed: (_previous, text) => text },
        }),
    })
  }),
)

export const node = makeLocationNode({
  service: Service,
  layer,
  deps: [
    Agent.node,
    HookRuntime.node,
    Bus.node,
    Database.node,
    DesignStore.node,
    llmClient,
    SessionModelRequest.node,
    modelLimitNode,
    Config.node,
    SessionGuardLog.node,
    SessionStore.node,
    SessionTodoStore.node,
    IntelligenceSettings.node,
    Intelligence.node,
    SessionRunnerModel.node,
    Model.node,
    Git.node,
  ],
})

/** History loads from the latest completed compaction, so a previous one is always the first message. */
const previousCompaction = (messages: ReadonlyArray<SessionMessage.Info>) => {
  const [first] = messages
  return first?.type === "compaction" && first.status === "completed" ? first : undefined
}

const transcript = (context: SessionContext.Loaded, messages: ReadonlyArray<SessionMessage.Info>) =>
  SessionModelRequest.baseTranscript({
    agent: context.agent.info,
    model: context.model,
    tools: context.tools,
    initial: context.initial,
    messages,
    prune: context.prune,
  })

/**
 * `older` gets summarized; `recent` keeps the newest complete user exchanges within both configured limits.
 * Undefined when there is nothing to compact.
 *
 * The verbatim part extends past the token allowance to the start of the latest exchange, or to everything since
 * the previous checkpoint, only while it leaves `room`: a long exchange a checkpoint carried whole could never be
 * compacted under the window, so the newest messages within the allowance stay and the rest is summarized.
 */
const splitConversation = (
  messages: ReadonlyArray<SessionMessage.Info>,
  keep: number,
  turns?: number,
  preserve = Number.POSITIVE_INFINITY,
  room = Number.POSITIVE_INFINITY,
) => {
  const entries = messages.flatMap((message, index) => {
    const text = messageToText(message)
    return text ? [{ message, text, index }] : []
  })
  if (entries.length === 0) return undefined

  const byBudget = recentStart(entries, keep, previousCompaction(messages))
  const users = entries.flatMap((entry, index) => (entry.message.type === "user" ? [index] : []))
  const byTurns =
    turns === undefined ? 0 : turns === 0 || !users.length ? entries.length : (users.at(-turns) ?? users[0] ?? 0)
  const split = (first: number) => {
    const start = entries[Math.max(first, byTurns)]?.index ?? messages.length
    const retained = messages[start]
    // The final tool step of a single exchange also belongs in the summarizer's input so it can
    // account for the work already performed. Its verbatim copy remains available for the next step.
    const throughTool =
      byBudget.allowance === 0 &&
      start === entries.at(-1)?.index &&
      retained?.type === "assistant" &&
      retained.finish === "tool-calls"
    return {
      older: messages.slice(0, throughTool ? start + 1 : start),
      recent: recentOf(messages.slice(start), preserve),
    }
  }
  const extended = split(byBudget.start)
  if (byBudget.start >= byBudget.allowance || Token.estimate(extended.recent) <= room) return extended
  return split(byBudget.allowance)
}

/**
 * The verbatim part of a checkpoint. A latest request larger than `preserve` on its own, such as a huge paste, keeps
 * its head and tail, or every later request would carry it whole and the checkpoint could never free room.
 */
const recentOf = (messages: ReadonlyArray<SessionMessage.Info>, preserve: number) => {
  const entries = messages.flatMap((message) => {
    const text = messageToText(message)
    return text ? [{ message, text }] : []
  })
  const latest = entries.findLast((entry) => entry.message.type === "user")
  // Redacted before the elision, which could otherwise leave part of a secret on either side of its marker.
  return entries
    .map((entry) => {
      const text = Redact.redact(entry.text)
      return entry === latest ? elideMiddle(text, preserve) : text
    })
    .join("\n\n")
}

/**
 * The request messages a compaction reads, with secrets redacted so a checkpoint has none to repeat: text, tool call
 * inputs and tool results. Reasoning and provider compaction items stay as they are, since a provider may verify them
 * byte for byte when they are replayed.
 */
const redactMessages = (messages: ReadonlyArray<Message>) =>
  messages.map((message) =>
    Message.make({
      ...message,
      content: message.content.map((part): ContentPart => {
        if (part.type === "text") return { ...part, text: Redact.redact(part.text) }
        if (part.type === "tool-call") return { ...part, input: Redact.redactDeep(part.input) }
        if (part.type !== "tool-result") return part
        if (part.result.type === "content")
          return {
            ...part,
            result: {
              ...part.result,
              value: part.result.value.map((item) =>
                item.type === "text" ? { ...item, text: Redact.redact(item.text) } : item,
              ),
            },
          }
        return { ...part, result: { ...part.result, value: Redact.redactDeep(part.result.value) } }
      }),
    }),
  )

/**
 * What a prepared summary depends on: the instruction baseline and the messages it covers. The model is left out, as
 * the summary may be written by the S2 transformations model and stays valid text across a model switch. The
 * restricted marker is part of it: a message marked after a draft began leaves the draft stale, as it may carry it.
 */
const fingerprint = (context: SessionContext.Loaded, count: number) =>
  JSON.stringify([context.initial, context.messages.slice(0, count), VaultRestricted.read(context.session.metadata)])

/** Where the verbatim text starts within the token allowance. */
const recentStart = (
  entries: ReadonlyArray<{ readonly message: SessionMessage.Info; readonly text: string }>,
  keep: number,
  previous: SessionMessage.CompactionCompleted | undefined,
) => {
  // The retained tail is text, so a tool-heavy turn can be split at a message boundary.
  const withinBudget = oldestToDrop(entries, (entry) => Token.estimate(entry.text) + 1, keep)
  if (withinBudget > 0 && withinBudget < entries.length) return { start: withinBudget, allowance: withinBudget }
  // Preserve the newest step when it alone exceeds the soft tail target. The caller still checks the context window.
  const allowance = Math.min(withinBudget, entries.length - 1)
  const userBoundary = entries.findLastIndex((entry, index) => index <= allowance && entry.message.type === "user")
  if (userBoundary > 0 && withinBudget > 0) return { start: userBoundary, allowance }

  // Everything fits. Keep only the latest exchange so there is an older part left to summarize.
  const latestUser = entries.findLastIndex((entry) => entry.message.type === "user")
  if (latestUser > 0) return { start: latestUser, allowance }
  const latest = entries.at(-1)?.message
  if (
    entries.length > 1 &&
    withinBudget < entries.length &&
    latest?.type === "assistant" &&
    latest.finish === "tool-calls"
  )
    return { start: entries.length - 1, allowance }

  // One exchange, nothing older. Summarize it all and keep nothing, unless a previous summary already
  // kept recent text, in which case keep everything and summarize only the summary before it.
  return { start: previous?.recent ? 0 : entries.length, allowance }
}

const oldestToDrop = <T>(items: ReadonlyArray<T>, size: (item: T) => number, budget: number) => {
  let total = 0
  let start = items.length
  while (start > 0) {
    const next = total + size(items[start - 1])
    if (next > budget) break
    total = next
    start--
  }
  return start
}

/** One message as the recent, verbatim part of a summary shows it. Empty for messages that part leaves out. */
const messageToText = (message: SessionMessage.Info): string => {
  switch (message.type) {
    // Earlier summaries and instruction updates are handled outside the recent part.
    case "compaction":
    case "system":
      return ""

    case "user": {
      const skills =
        message.skills?.flatMap((skill) =>
          skill.text === undefined ? [] : [`[Skill activated: ${skill.name}]\n${skill.text}`],
        ) ?? []
      const files =
        message.files?.map((file) => {
          const name = file.name ?? (file.source.type === "uri" ? file.source.uri : "inline attachment")
          return `[Attached ${file.mime}: ${name}]`
        }) ?? []
      return [...skills, `[User]: ${message.text}`, ...files].join("\n")
    }

    case "location-switched":
      return `[User]: The working directory has been changed to ${message.location.directory}.`

    case "assistant":
      return message.content
        .flatMap((part) => {
          if (part.type === "text") return [`[Assistant]: ${part.text}`]
          if (part.type === "reasoning") return part.text ? [`[Assistant reasoning]: ${part.text}`] : []

          const input = typeof part.state.input === "string" ? part.state.input : JSON.stringify(part.state.input)
          const call = `[Assistant tool call]: ${part.name}(${input})`
          if (part.state.status === "completed") {
            return [call, `[Tool result]: ${truncateToolOutput(serializeToolContent(part.state.content))}`]
          }
          if (part.state.status === "error") return [call, `[Tool error]: ${part.state.error.message}`]
          return [call]
        })
        .join("\n")

    case "synthetic":
      return `[Synthetic context]: ${message.text}`

    case "skill":
      return `[Skill activated: ${message.name}]\n${message.text}`

    case "shell":
      if (message.metadata?.background === true) return ""
      return `[Shell]: ${message.command}\n${truncateToolOutput(message.output?.output ?? "")}`

    default:
      return ""
  }
}

const truncateToolOutput = (value: string) => {
  if (value.length <= TOOL_OUTPUT_MAX_CHARS) return value

  // Count code points so a surrogate pair is never split.
  let end = 0
  let kept = 0
  for (const char of value) {
    if (kept === TOOL_OUTPUT_MAX_CHARS) break
    end += char.length
    kept++
  }
  if (end === value.length) return value
  return `${value.slice(0, end)}\n[truncated]`
}

/** One request message as a flattened transcript line. Empty for what the transcript leaves out. */
const flattenMessage = (message: Message) => {
  if (message.role === "system") return ""
  return message.content
    .flatMap((part) => {
      if (part.type === "text")
        return part.text ? [`[${message.role === "user" ? "User" : "Assistant"}]: ${part.text}`] : []
      if (part.type === "media") return [`[${part.media.mediaType} omitted]`]
      if (part.type === "tool-call") return [`[Assistant tool call]: ${part.name}(${JSON.stringify(part.input) ?? ""})`]
      if (part.type !== "tool-result") return []
      const result = part.result
      const output =
        result.type === "content"
          ? serializeToolContent(result.value)
          : typeof result.value === "string"
            ? result.value
            : (JSON.stringify(result.value) ?? "")
      const label = result.type === "error" ? "Tool error" : "Tool result"
      return [`[${label}]: ${truncateToolOutput(output)}`]
    })
    .join("\n")
}

const serializeToolContent = (content: ReadonlyArray<SessionMessage.ToolStateCompleted["content"][number]>) =>
  content
    .map((item) => {
      if (item.type === "text") return item.text
      return `[Attached ${item.mime}${item.name === undefined ? "" : `: ${item.name}`}]`
    })
    .join("\n")

/** The newest whole, real user messages within token and turn limits: no synthetic guidance or partial attachments. */
export const recentUserMessages = (
  messages: ReadonlyArray<SessionMessage.Info>,
  model: Pick<SessionContext.Loaded["model"], "ref" | "capabilities">,
  keep: number,
  turns?: number,
) => {
  const users = messages
    .filter((message) => message.type === "user")
    .map((message) => ({ ...message, skills: undefined }))
  const sendable = SessionModelRequest.boundImages(
    SessionModelRequest.unsupportedParts(toLLMMessages(users, model.ref), model.capabilities),
  )
  const recent = sendable.slice(oldestToDrop(sendable, estimateMessage, keep))
  if (turns === undefined) return recent
  if (turns === 0) return []
  return recent.slice(-turns)
}

export type PromptEstimate = { readonly measured: number; readonly estimated: number }

export const estimateContext = (context: SessionContext.Loaded, ratio = 1, supplied?: PromptEstimate) => {
  const prompt = supplied ?? estimatePrompt(context)
  return prompt.measured + Math.ceil(prompt.estimated * ratio)
}

/** The prompt size: `measured` is what the provider reported at the latest response, `estimated` is the text since. */
export const estimatePrompt = (context: SessionContext.Loaded, ratio = 1) => {
  if (
    SessionToolOutputPrune.apply(context.messages, context.prune, context.tools).some(
      (message, index) => message !== context.messages[index],
    )
  ) {
    const base = transcript(context, context.messages)
    const sent = SessionModelRequest.boundImages(
      SessionModelRequest.unsupportedParts(base.messages, context.model.capabilities),
    )
    return {
      measured: 0,
      estimated: Math.ceil(
        estimateRequest({ system: base.system, tools: context.tools.definitions, messages: sent }) * ratio,
      ),
    }
  }
  const anchorIndex = context.messages.findLastIndex((message) => hasMeasuredPrompt(message, context.model.ref))
  const anchor = context.messages[anchorIndex]
  const base = transcript(context, context.messages.slice(Math.max(0, anchorIndex)))
  // TODO: Pass compaction history the runner has already shaped. This and `recentUserMessages` repeat the
  // runner's unsupported-media and image-budget passes; here the image budget only sees images since the anchor,
  // so image-heavy sessions can estimate high.
  const sent = SessionModelRequest.boundImages(
    SessionModelRequest.unsupportedParts(base.messages, context.model.capabilities),
  )
  // The anchor's usage covers its own output, but not its local tool results, which the provider never saw.
  const unmeasured = sent.filter((message) => message.role !== "assistant" || message.id !== anchor?.id)

  if (anchor?.type !== "assistant" || !anchor.tokens)
    return {
      measured: 0,
      estimated: Math.ceil(
        estimateRequest({ system: base.system, tools: context.tools.definitions, messages: unmeasured }) * ratio,
      ),
    }

  const tokens = anchor.tokens
  return {
    measured: tokens.input + tokens.cache.read + tokens.cache.write + tokens.output + tokens.reasoning,
    estimated: Math.ceil(unmeasured.reduce((sum, message) => sum + estimateMessage(message), 0) * ratio),
  }
}

/**
 * The largest request the model takes while leaving room for its reply: 10% of the window, or `RESERVE_MIN` when that
 * is more. The summary request is capped at the same size, so its output limit is whatever the reserve leaves. A window
 * too small to give up `RESERVE_MIN` keeps 10%.
 */
const calculateCeiling = (limit: SessionContext.Loaded["model"]["limit"], buffer: Settings["buffer"]) => {
  // Unknown limits are reported as 0. An unknown input limit falls back to the context window; with no window at
  // all, only a provider rejection can limit the request.
  const window = limit.input || limit.context
  if (window <= 0) return Number.POSITIVE_INFINITY
  // A reserve inherited from a larger model must not leave the current model with no prompt budget.
  const reserve = typeof buffer === "string" ? Math.floor((window * Number.parseFloat(buffer)) / 100) : buffer
  if (reserve !== undefined && reserve < window) return window - reserve
  return window - Math.max(Math.floor(window * 0.1), window >= 2 * RESERVE_MIN ? RESERVE_MIN : 0)
}

/**
 * Another provider's count may describe a native window this model cannot replay. History then holds the original
 * messages that window stood for, which the count leaves out, so only the current provider's counts are trusted.
 */
const hasMeasuredPrompt = (message: SessionMessage.Info, model: SessionContext.Loaded["model"]["ref"]) =>
  message.type === "assistant" &&
  message.model.providerID === model.providerID &&
  !message.error &&
  message.tokens !== undefined &&
  message.tokens.input + message.tokens.cache.read + message.tokens.cache.write > 0

export const estimateRequest = (request: Pick<LLMRequest, "system" | "tools" | "messages">) =>
  request.system.reduce((sum, part) => sum + Token.estimate(part.text), 0) +
  request.tools.reduce((sum, tool) => sum + estimateTool(tool), 0) +
  request.messages.reduce((sum, message) => sum + estimateMessage(message), 0)

/** Only what providers receive; `metadata` and `native` stay local. */
const estimateTool = (tool: ToolEntry): number => {
  if (tool.type === "tool") return Token.estimate(tool.name + tool.description + JSON.stringify(tool.inputSchema))
  return (
    Token.estimate(tool.name + (tool.description ?? "")) +
    tool.tools.reduce((sum, entry) => sum + estimateTool(entry), 0)
  )
}

const estimateMessage = (message: Message) => message.content.reduce((sum, part) => sum + estimatePart(part), 0)

const estimatePart = (part: ContentPart): number => {
  // An encrypted native compaction has no locally measurable size.
  if (part.type === "compaction") return Token.estimate(part.text ?? "")
  if (part.type === "effort") return 0
  if (part.type === "text" || part.type === "reasoning") return Token.estimate(part.text)
  if (part.type === "media") return estimateMedia(part.media.mediaType)
  if (part.type === "tool-call") return Token.estimate(part.name + (JSON.stringify(part.input) ?? ""))

  if (part.result.type === "content")
    return part.result.value.reduce(
      (sum, content) => sum + (content.type === "text" ? Token.estimate(content.text) : estimateMedia(content.mime)),
      0,
    )
  const value = part.result.value
  return Token.estimate(typeof value === "string" ? value : (JSON.stringify(value) ?? ""))
}

const estimateMedia = (mime: string) => {
  const type = mime.toLowerCase()
  if (type.startsWith("image/")) return IMAGE_TOKEN_ESTIMATE
  if (type === "application/pdf") return PDF_TOKEN_ESTIMATE
  return 0
}
