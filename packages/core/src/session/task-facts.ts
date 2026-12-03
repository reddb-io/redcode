export * as SessionTaskFacts from "./task-facts.js"

import { SubagentReview } from "@opencode/schema/subagent-review"
import { SessionTodo } from "@opencode/schema/session-todo"
import { createHash } from "node:crypto"
import path from "node:path"
import { asc, eq } from "drizzle-orm"
import { Context, DateTime, Effect, Layer, Option, Schema } from "effect"
import { makeGlobalNode } from "@opencode/util/effect/app-node"
import { Database } from "../database/database.js"
import { IntelligenceEvaluation } from "../intelligence/evaluation.js"
import type { MessageDecodeError } from "./error.js"
import { SessionTaskExternal } from "./task-external.js"
import { SessionMessage } from "./message.js"
import { SessionHistory } from "./history.js"
import { SessionInbox } from "./inbox.js"
import { SessionSchema } from "./schema.js"
import { SessionMessageTable, SessionTable } from "./sql.js"

export type Kind = "edit" | "verification" | "bookkeeping" | "other"
export type Result = {
  sessionID?: SessionSchema.ID
  callID: string
  messageID: string
  tool: string
  hash: string
  completed: number
  started?: number
  successful: boolean
  errored: boolean
  /** File edits invalidate earlier evidence; verification commands are evidence but never invalidate. */
  kind: Kind
  /**
   * Files an edit touched, when the input names them, absolute against the session directory; a design
   * tool's scope is its design (`design:<id>`). Empty means unknown, which matches every proof.
   */
  paths: string[]
  settled: boolean
  /**
   * Left pending or running in an assistant message that has since closed — a crashed or aborted
   * turn. Such a part is reported settled and errored: it neither proves nor invalidates anything,
   * and it is not "still running".
   */
  abandoned: boolean
  /** The failure text of an errored result; empty otherwise. */
  error: string
  exit?: number
  input: unknown
  integrationVerification?: SessionTodo.IntegrationVerification
  summary: string
}
/** A user request as the task gate reads it; `pending` when admitted to the inbox but not promoted. */
export type Request = { id: string; text: string; created: number; pending?: boolean }
export const hash = (value: unknown) =>
  createHash("sha256")
    .update(JSON.stringify(value) ?? "null")
    .digest("hex")
const edits = new Set([
  "write",
  "edit",
  "patch",
  "apply_patch",
  "multiedit",
  "design_edit",
  "design_generate",
  "design_asset",
])
/**
 * Results that check work rather than change it: shell commands (successful only on exit 0) and the
 * design tools that render or export the current revision. Only these are ever selected as evidence
 * on the model's behalf, and they never invalidate earlier evidence.
 */
const verifications = new Set(["bash", "shell", "design_preview", "design_export", "design_jobs"])
const bookkeeping = new Set(["todowrite", "todoread", "task_reconcile", "plan_exit", "goal_status", "goal_complete"])
export const kind = (tool: string): Kind =>
  edits.has(tool) ? "edit" : verifications.has(tool) ? "verification" : bookkeeping.has(tool) ? "bookkeeping" : "other"

/** Scope of a design tool's result: the design it edited, previewed or exported, not a file. */
export const DESIGN = "design:"
const designs = new Set([
  "design_edit",
  "design_generate",
  "design_asset",
  "design_preview",
  "design_export",
  "design_jobs",
])
const scoped = (entries: ReadonlyArray<string>) =>
  entries.length > 0 && entries.every((entry) => entry.startsWith(DESIGN))

const DRIVE = /^[A-Za-z]:/
/** A raw path spelled the Windows way: a drive letter, a backslash, or `/C:/`. */
const windowsish = (entry: string) => DRIVE.test(entry) || entry.includes("\\") || /^\/[A-Za-z]:(\/|$)/.test(entry)

/**
 * Forward slashes and a lower-case drive. Win32 device prefixes (`\\?\C:\`, `\\.\C:\`, `\\?\UNC\`) and
 * `/C:/` are unwrapped. When Windows is in play, git-bash's `/c/` names drive C and the whole path is
 * lower-cased, because Windows paths are case-insensitive; on POSIX, `/c` is an ordinary directory.
 */
const posix = (entry: string, windows: boolean) => {
  let value = entry
    .replaceAll("\\", "/")
    .replace(/^\/\/[?.]\/UNC\//i, "//")
    .replace(/^\/\/[?.]\/(?=[A-Za-z]:)/, "")
    .replace(/^\/(?=[A-Za-z]:(\/|$))/, "")
  if (windows) value = value.replace(/^\/([A-Za-z])(?=\/|$)/, "$1:").toLowerCase()
  return DRIVE.test(value) ? value[0]!.toLowerCase() + value.slice(1) : value
}
/** `c:/a` → `c:` and `/a`; `c:a` (drive-relative) → `c:` and `a`; no drive → `` and the path. */
const drive = (entry: string) => {
  const match = /^[a-z]:/.exec(entry)
  return match ? ([match[0], entry.slice(2)] as const) : (["", entry] as const)
}
/** A relative path with no base: `./` and leading `../` only say the root is unknown. */
const unrooted = (rest: string) =>
  path.posix
    .normalize(rest || ".")
    .replace(/^(\.\.?\/)+/, "")
    .replace(/^\.\.?$/, "")
const trim = (entry: string) => (entry.length > 1 ? entry.replace(/\/+$/, "") : entry)

/**
 * One spelling for a path on every platform: forward slashes, `.` and `..` resolved, relative forms
 * joined to the session directory, a lower-case drive kept and a UNC root's double slash kept. A
 * drive-relative `C:foo` never borrows another drive's directory: its root on C is unknown.
 */
const normal = (entry: string, directory?: string, windows = false) => {
  if (entry.startsWith(DESIGN)) return entry
  const win = windows || windowsish(entry) || (!!directory && windowsish(directory))
  const value = posix(entry, win)
  const [root, rest] = drive(value)
  if (rest.startsWith("/")) {
    const unc = rest.startsWith("//") ? "/" : ""
    return root + unc + trim(path.posix.normalize(rest))
  }
  if (root || !directory) return root + trim(unrooted(rest))
  const [base, within] = drive(posix(directory, win))
  const unc = within.startsWith("//") ? "/" : ""
  return base + unc + trim(path.posix.join(within || "/", rest))
}

/**
 * Whether two normalised paths name the same file or one contains the other. A path without a drive
 * matches either drive; paths on different drives never overlap. A relative path, whose root is
 * unknown, overlaps any path containing it as whole segments, and an empty one overlaps everything.
 */
const related = (left: string, right: string) => {
  const [dx, x] = drive(left)
  const [dy, y] = drive(right)
  if (dx && dy && dx !== dy) return false
  if (!x || !y) return true
  const inside = (outer: string, inner: string) =>
    !inner.startsWith("/") && (outer.includes(`/${inner}/`) || outer.startsWith(`${inner}/`))
  return (
    x === y ||
    x.endsWith(`/${y}`) ||
    y.endsWith(`/${x}`) ||
    x.startsWith(`${y}/`) ||
    y.startsWith(`${x}/`) ||
    inside(x, y) ||
    inside(y, x)
  )
}

/**
 * Whether an edit's files overlap a proof's files; a side without paths is treated as touching
 * everything, and a directory (a grep or glob root) overlaps the files beneath it. A design edit is
 * scoped to its design: it overlaps only proofs about that design, never a shell check or a read. A
 * file edit still overlaps a design proof, whose files are not known.
 */
export const overlaps = (edit: ReadonlyArray<string>, proof: ReadonlyArray<string>) => {
  // A Windows path on either side makes the comparison a Windows one for both.
  const windows = [...edit, ...proof].some(windowsish)
  const a = edit.map((entry) => normal(entry, undefined, windows))
  const b = proof.map((entry) => normal(entry, undefined, windows))
  if (scoped(a)) return b.some((entry) => a.includes(entry))
  if (scoped(b)) return true
  return !a.length || !b.length || a.some((x) => b.some((y) => related(x, y)))
}

/**
 * What a tool's input names: explicit path fields or the file headers of a patch, resolved against the
 * session directory, or the design a design tool works on.
 */
export function paths(tool: string, input: unknown, directory?: string): string[] {
  if (bookkeeping.has(tool) || typeof input !== "object" || input === null) return []
  const record = input as Record<string, unknown>
  if (designs.has(tool)) return typeof record.id === "string" && record.id ? [`${DESIGN}${record.id}`] : []
  if (verifications.has(tool)) return []
  const named = ["filePath", "path", "file_path"].flatMap((key) =>
    typeof record[key] === "string" && record[key] ? [record[key] as string] : [],
  )
  const patch =
    typeof record.patchText === "string"
      ? [...record.patchText.matchAll(/^\*\*\* (?:Add File|Update File|Delete File|Move to): (.+)$/gm)].map((match) =>
          match[1]!.trim(),
        )
      : []
  return [...new Set([...named, ...patch].map((entry) => normal(entry, directory)))]
}

const inspecting = new Set([
  "ls",
  "cat",
  "pwd",
  "echo",
  "printf",
  "true",
  ":",
  "head",
  "tail",
  "wc",
  "find",
  "grep",
  "rg",
  "which",
  "type",
  "stat",
  "file",
  "tree",
  "less",
  "more",
  "whoami",
  "date",
  "env",
  "cd",
  "du",
  "df",
])
const inspectingGit = new Set(["status", "diff", "log", "show", "branch", "remote", "rev-parse"])
const shells = new Set(["bash", "sh", "zsh", "dash"])

type Word = { text: string; quoted: boolean }
/**
 * Splits a command into steps of words, honouring quotes and backslashes. Returns `undefined` for
 * anything it will not vouch for: a redirect into a file, command substitution or an unclosed quote.
 */
function steps(command: string): Word[][] | undefined {
  const out: Word[][] = [[]]
  let word: Word | undefined
  const push = () => {
    if (word) out.at(-1)!.push(word)
    word = undefined
  }
  const extend = (text: string, quoted = false) => {
    word = { text: (word?.text ?? "") + text, quoted: (word?.quoted ?? false) || quoted }
  }
  for (let i = 0; i < command.length; i++) {
    const char = command[i]!
    if (char === "'" || char === '"') {
      const end = command.indexOf(char, i + 1)
      if (end === -1) return undefined
      const inner = command.slice(i + 1, end)
      if (char === '"' && /\$\(|`/.test(inner)) return undefined
      extend(inner, true)
      i = end
      continue
    }
    if (char === "\\") {
      extend(command[i + 1] ?? "")
      i++
      continue
    }
    if (char === "`" || (char === "$" && command[i + 1] === "(")) return undefined
    if (/\s/.test(char) && char !== "\n") {
      push()
      continue
    }
    if (char === ">") {
      // Only a duplicate of another descriptor (`2>&1`) or a discard (`>/dev/null`) writes nothing.
      const fd = word && !word.quoted && /^\d*$/.test(word.text) ? word : undefined
      if (word && !fd) push()
      word = undefined
      let j = i + 1
      if (command[j] === ">") j++
      if (command[j] === "&" && /\d|-/.test(command[j + 1] ?? "")) {
        i = j + 1
        continue
      }
      while (command[j] === " ") j++
      if (!command.startsWith("/dev/null", j) || /[^\s;&|)]/.test(command[j + 9] ?? " ")) return undefined
      i = j + 8
      continue
    }
    if (char === "<") {
      push()
      continue
    }
    if (";|&\n()".includes(char)) {
      push()
      if (out.at(-1)!.length) out.push([])
      continue
    }
    extend(char)
  }
  push()
  return out.filter((step) => step.length)
}

/** One sed command that only prints: an optional address or range, then `p`, `=`, `q`, `n` or nothing. */
const SED_ADDRESS = String.raw`(?:\d+|\$|\/(?:[^\/\\]|\\.)*\/)(?:~\d+)?`
const SED_PRINT = new RegExp(
  String.raw`^\s*(?:${SED_ADDRESS}(?:\s*,\s*(?:${SED_ADDRESS}|[+~]\d+))?)?\s*!?\s*[p=qn]?\s*$`,
)

/**
 * `sed -n` with scripts made only of addresses and print commands. Anything else can write: `w`, `W`,
 * `e`, an `s` with a `w` or `e` flag, a script file, or editing in place.
 */
function sedPrints(args: string[]) {
  if (!args.some((arg) => /^-[A-Za-z]*n[A-Za-z]*$/.test(arg) || arg === "--quiet" || arg === "--silent")) return false
  if (args.some((arg) => /^-[A-Za-z]*[if]/.test(arg) || arg.startsWith("--in-place") || arg.startsWith("--file")))
    return false
  const scripts: string[] = []
  let explicit = false
  for (let index = 0; index < args.length; index++) {
    const arg = args[index]!
    if (arg === "-e" || arg === "--expression") {
      explicit = true
      scripts.push(args[++index] ?? "")
    } else if (arg.startsWith("--expression=")) {
      explicit = true
      scripts.push(arg.slice("--expression=".length))
    }
  }
  if (!explicit) {
    const script = args.find((arg) => !arg.startsWith("-"))
    if (script === undefined) return false
    scripts.push(script)
  }
  return scripts.every((script) => script.split(/[;\n]/).every((command) => SED_PRINT.test(command)))
}

function inspects(words: Word[]): boolean {
  const args = words.map((entry) => entry.text)
  while (args.length && /^[A-Za-z_][A-Za-z0-9_]*=/.test(args[0]!)) args.shift()
  const [program, ...rest] = args
  if (program === undefined) return true
  if (program === "env") {
    const index = rest.findIndex((arg) => !arg.startsWith("-") && !/^[A-Za-z_][A-Za-z0-9_]*=/.test(arg))
    return index === -1 || inspects(rest.slice(index).map((text) => ({ text, quoted: false })))
  }
  if (shells.has(program)) {
    const flag = rest.findIndex((arg) => /^-[A-Za-z]*c[A-Za-z]*$/.test(arg))
    return flag !== -1 && rest[flag + 1] !== undefined && readOnly({ command: rest[flag + 1] })
  }
  if (program === "git") {
    let index = 0
    while (index < rest.length && rest[index]!.startsWith("-")) index += ["-C", "-c"].includes(rest[index]!) ? 2 : 1
    const [sub, ...options] = rest.slice(index)
    if (!sub || !inspectingGit.has(sub)) return false
    // `git branch x`, `git branch -D x` and `git remote add` change things; bare listings do not.
    if (sub === "branch")
      return options.every((arg) => ["-a", "-r", "-v", "-vv", "--all", "--list", "--show-current"].includes(arg))
    if (["log", "diff", "show"].includes(sub) && options.some((arg) => arg.startsWith("--output"))) return false
    if (sub === "remote")
      return options.every((arg) => ["-v", "--verbose"].includes(arg)) || ["show", "get-url"].includes(options[0] ?? "")
    return true
  }
  if (program === "sed") return sedPrints(rest)
  if (program === "find")
    return !rest.some((arg) =>
      ["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls"].includes(arg),
    )
  if (program === "tree") return !rest.some((arg) => arg === "-o" || arg.startsWith("-o"))
  if (program === "rg") return !rest.some((arg) => arg === "--pre" || arg.startsWith("--pre="))
  return inspecting.has(program)
}

/**
 * A shell command that only looks at things: every step of it is a listing, a print, a search, a
 * `sed -n` or a read-only git query, including inside `bash -c` and subshells, with no output
 * redirected into a file. Exiting 0 proves nothing about a task, so such a command is never recorded
 * as a verification on the model's behalf.
 */
export function readOnly(input: unknown): boolean {
  const value = typeof input === "object" && input !== null ? (input as { command?: unknown }).command : undefined
  if (typeof value !== "string" || !value.trim()) return false
  const parsed = steps(value)
  return !!parsed && parsed.every(inspects)
}

/** The command a shell result ran, cut to `limit` characters, for quoting it back to the model. */
export function command(input: unknown, limit = 120) {
  const value = typeof input === "object" && input !== null ? (input as { command?: unknown }).command : undefined
  if (typeof value !== "string" || !value.trim()) return undefined
  const text = value.trim()
  return text.length > limit ? `${text.slice(0, limit)}…` : text
}

const decodeIntegrationVerification = Schema.decodeUnknownOption(SessionTodo.IntegrationVerification)

/** Derive evidence from the ordered projection, including results outside the compacted model window. */
export function project(
  messages: ReadonlyArray<SessionMessage.Info>,
  directory?: string,
  sessionID?: SessionSchema.ID,
): Result[] {
  return messages.flatMap((message) =>
    message.type === "assistant"
      ? message.content.flatMap((part) => {
          if (part.type !== "tool") return []
          const settled = part.state.status === "completed" || part.state.status === "error"
          const abandoned =
            !settled &&
            (message.time.completed !== undefined || message.finish !== undefined || message.error !== undefined)
          const input = part.state.input
          const metadata = part.state.status === "completed" ? (part.state.metadata ?? {}) : {}
          return [
            {
              ...(sessionID ? { sessionID } : {}),
              integrationVerification: Option.getOrUndefined(
                decodeIntegrationVerification(metadata.integrationVerification),
              ),
              callID: part.id,
              messageID: message.id,
              tool: part.name,
              hash:
                typeof part.providerState?.__redcodeV1EvidenceHash === "string"
                  ? part.providerState.__redcodeV1EvidenceHash
                  : hash(part.state),
              started: DateTime.toEpochMillis(part.time.ran ?? part.time.created),
              completed: DateTime.toEpochMillis(part.time.completed ?? part.time.ran ?? part.time.created),
              ...(typeof metadata.exit === "number"
                ? { exit: metadata.exit }
                : typeof metadata.exitCode === "number"
                  ? { exit: metadata.exitCode }
                  : {}),
              successful: part.state.status === "completed" && success(part.name, metadata),
              errored: part.state.status === "error" || abandoned,
              kind: kind(part.name),
              paths: paths(part.name, input, directory),
              settled: settled || abandoned,
              abandoned,
              error: part.state.status === "error" ? errorText(part.state.error) : "",
              input,
              summary: JSON.stringify({
                input,
                status: part.state.status,
                error: part.state.status === "error" ? errorText(part.state.error) : undefined,
                output:
                  part.state.status === "completed"
                    ? part.state.content.filter((item) => item.type === "text")
                    : undefined,
              }),
            },
          ]
        })
      : [],
  )
}

/** Keep result status, origin and freshness separate from its bounded text. */
export function evidence(results: ReadonlyArray<Result>, limit = 16) {
  const usable = results.filter((result) => result.kind !== "bookkeeping")
  return {
    total: usable.length,
    omitted: Math.max(0, usable.length - limit),
    calls: usable.slice(-limit).map((result) => {
      const at = results.indexOf(result)
      const invalidated =
        result.kind === "edit"
          ? []
          : results
              .filter(
                (edit) =>
                  edit.kind === "edit" &&
                  overlaps(edit.paths, result.paths) &&
                  ((!edit.settled && !edit.abandoned) ||
                    (edit.successful &&
                      (edit.completed > result.completed ||
                        (edit.completed === result.completed && results.indexOf(edit) > at)))),
              )
              .map((edit) => edit.callID)
      return {
        callID: result.callID,
        messageID: result.messageID,
        tool: result.tool,
        hash: result.hash,
        kind: result.kind,
        paths: result.paths,
        completed: result.completed,
        successful: result.successful,
        settled: result.settled,
        abandoned: result.abandoned,
        error: result.error,
        exit: result.exit,
        fresh: result.successful && result.settled && invalidated.length === 0,
        invalidatedBy: invalidated,
        detail: IntelligenceEvaluation.evidence(result.summary, {
          reference: `${result.messageID}/${result.callID}`,
          limit: 2_000,
        }),
      }
    }),
  }
}

const make = Effect.gen(function* () {
  const { db } = yield* Database.Service

  // Foreign results can invalidate parent proofs, but never prove parent completion.
  const delegatedEdits = Effect.fn("SessionTaskFacts.delegatedEdits")(function* (
    sessionID: SessionSchema.ID,
    tracked = false,
  ): Effect.fn.Return<Result[], MessageDecodeError> {
    const children = yield* db
      .select()
      .from(SessionTable)
      .where(eq(SessionTable.parent_id, sessionID))
      .all()
      .pipe(Effect.orDie)
    return (yield* Effect.forEach(children, (child) =>
      Effect.gen(function* () {
        const include = tracked || SubagentReview.read(child.metadata ?? undefined)?.task !== undefined
        if (!include) return []
        const rows = yield* db
          .select()
          .from(SessionMessageTable)
          .where(eq(SessionMessageTable.session_id, child.id))
          .orderBy(asc(SessionMessageTable.seq))
          .all()
          .pipe(Effect.orDie)
        const messages = yield* Effect.forEach(rows, (row) => SessionHistory.decodeMessageRow(db, row))
        return [
          ...project(messages, child.directory, child.id).filter((result) => result.kind === "edit"),
          ...(yield* delegatedEdits(child.id, true)),
        ]
      }),
    )).flat()
  })

  const load = Effect.fn("SessionTaskFacts.load")(function* (
    sessionID: SessionSchema.ID,
    options?: { descendants?: boolean },
  ) {
    const directory = (yield* db
      .select({ directory: SessionTable.directory })
      .from(SessionTable)
      .where(eq(SessionTable.id, sessionID))
      .get()
      .pipe(Effect.orDie))?.directory
    const rows = yield* db
      .select()
      .from(SessionMessageTable)
      .where(eq(SessionMessageTable.session_id, sessionID))
      .orderBy(asc(SessionMessageTable.seq))
      .all()
      .pipe(Effect.orDie)
    const messages = yield* Effect.forEach(rows, (row) => SessionHistory.decodeMessageRow(db, row))
    const pending = (yield* SessionInbox.list(db, sessionID))
      .filter((item): item is SessionInbox.User => item.type === "user")
      .map(
        (item): Request => ({
          id: item.id,
          text: item.payload.text,
          created: DateTime.toEpochMillis(item.time.created),
          pending: true,
        }),
      )
    const requests: Request[] = [
      ...messages.flatMap((message) =>
        message.type === "user"
          ? [{ id: message.id, text: message.text, created: DateTime.toEpochMillis(message.time.created) }]
          : [],
      ),
      ...pending,
    ]
    const results = [
      ...project(messages, directory, sessionID),
      ...(yield* delegatedEdits(sessionID, options?.descendants ?? false)),
    ].toSorted((a, b) => a.completed - b.completed)
    return { requests, results, sessionID, directory, deliveries: SessionTaskExternal.receipts(messages) }
  })

  const available = Effect.fn("SessionTaskFacts.available")(function* (sessionID: SessionSchema.ID) {
    const facts = yield* load(sessionID)
    return {
      requests: facts.requests
        .toSorted((a, b) => b.created - a.created)
        .slice(0, 5)
        .map((request) => ({ ...request, text: request.text.slice(0, 1_200) })),
      results: facts.results
        .filter((result) => result.kind !== "bookkeeping")
        .toSorted((a, b) => b.completed - a.completed)
        .slice(0, 20)
        .map((result) => ({
          callID: result.callID,
          messageID: result.messageID,
          tool: result.tool,
          successful: result.successful,
          summary:
            result.summary.length > 12_000
              ? `${result.summary.slice(0, 12_000)}\n[Result truncated; inspect the original tool result before claiming completion.]`
              : result.summary,
        })),
    }
  })
  return { load, available }
})

function errorText(error: unknown) {
  if (typeof error === "string") return error
  if (typeof error === "object" && error !== null && "message" in error && typeof error.message === "string")
    return error.message
  return ""
}

function success(tool: string, data: Record<string, unknown>) {
  if (bookkeeping.has(tool) || data.error || data.isError || data.timeout) return false
  if (tool === "bash" || tool === "shell") return data.exit === 0 || data.exitCode === 0
  if (tool === "design_export" && data.jobStatus !== undefined) return data.jobStatus === "completed"
  if (tool === "design_jobs") return data.verifiedCurrent === true
  return true
}

export class Service extends Context.Service<Service, Effect.Success<typeof make>>()("@redcode/SessionTaskFacts") {}
export const node = makeGlobalNode({ service: Service, layer: Layer.effect(Service, make), deps: [Database.node] })
