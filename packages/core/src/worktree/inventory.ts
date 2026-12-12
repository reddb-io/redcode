export * as WorktreeInventory from "./inventory.js"

import { lstat, opendir, readdir, realpath, stat } from "node:fs/promises"
import path from "node:path"
import { temporary } from "./placement.js"

// Client-side inventory shared by `redcode worktrees` and the TUI Worktrees dialog. It inspects Git and the
// filesystem from the calling process, so it describes the checkouts visible on this machine.

type GitEntry = {
  directory: string
  head: string
  branch?: string
  locked: boolean
  prunable: boolean
}

export type Entry = GitEntry & {
  path: string
  relative?: string
  strategy?: string
  registered: boolean
  primary: boolean
  current: boolean
  /** A `--tmp` session worktree under `<tmpdir>/redcode-worktrees/`. */
  temporary: boolean
  size: number
  sizePartial: boolean
  changes?: { tracked: number; untracked: number }
  ahead?: number
  behind?: number
  merged?: boolean
  activity?: number
  sessions: { id: string; title?: string; updated: number }[]
}

export type Session = {
  readonly id: string
  readonly title?: string
  readonly directory: string
  readonly updated: number
}

type Registration = { readonly directory: string; readonly strategy?: string }

async function gitEntriesAt(directory: string) {
  if (!Bun.which("git")) return []
  const result = await git(directory, ["worktree", "list", "--porcelain", "-z"])
  if (result.exit !== 0) return []
  return Promise.all(
    parse(result.output).map(async (entry) => ({ ...entry, directory: await canonical(entry.directory) })),
  )
}

/**
 * Collects every registered or Git-listed worktree of the repository containing `cwd`, with its size,
 * pending changes, divergence from the default branch, merge state, last activity and sessions.
 */
export async function collect(input: {
  readonly cwd: string
  readonly registered: ReadonlyArray<{ readonly directory: string; readonly strategy?: string }>
  readonly sessions: ReadonlyArray<Session>
}) {
  return inspect(input, await gitEntriesAt(input.cwd))
}

async function inspect(
  input: {
    readonly cwd: string
    readonly registered: ReadonlyArray<Registration>
    readonly sessions: ReadonlyArray<Session>
  },
  gitEntries: GitEntry[],
  globalDirectories?: ReadonlySet<string>,
  active?: ReadonlySet<string>,
) {
  const root = gitEntries[0]?.directory
  const base = root ? await defaultBranch(root) : undefined
  const gone = root && !globalDirectories ? await goneBranches(root) : new Set<string>()
  const mergedPRs = root && !globalDirectories ? await mergedPullRequests(root) : new Set<string>()
  const directories = [
    ...new Set([...input.registered.map((entry) => entry.directory), ...gitEntries.map((entry) => entry.directory)]),
  ]
  const ordered = directories.toSorted((a, b) => b.length - a.length)
  const owner = (directory: string) => ordered.find((item) => contains(item, directory))
  const currentDirectory = owner(input.cwd)
  const sessionsByDirectory = new Map<string, Entry["sessions"]>()
  for (const session of input.sessions) {
    const directory = owner(session.directory)
    if (!directory) continue
    const sessions = sessionsByDirectory.get(directory) ?? []
    sessions.push({ id: session.id, title: session.title, updated: session.updated })
    sessionsByDirectory.set(directory, sessions)
  }
  const skip = globalDirectories ?? new Set(gitEntries.map((item) => item.directory))
  let remaining = 2_000
  let unmeasured = gitEntries.filter(
    (entry) => !entry.prunable && (!globalDirectories || entry.directory !== root),
  ).length
  const entries: Entry[] = []
  for (const directory of directories) {
    if (globalDirectories && directory === root) continue
    const stored = input.registered.find((entry) => entry.directory === directory)
    const found = gitEntries.find((entry) => entry.directory === directory)
    const sessions = sessionsByDirectory.get(directory) ?? []
    const sessionActivity = sessions.reduce((latest, session) => Math.max(latest, session.updated), 0)
    const current =
      currentDirectory === directory ||
      Date.now() - sessionActivity < 3_600_000 ||
      sessions.some((session) => active?.has(session.id))
    const primary = root === directory
    const relative = root ? path.relative(root, directory) : undefined
    const shared = {
      directory,
      path: directory,
      relative: root && relative && contains(root, directory) ? relative.split(path.sep).join("/") : undefined,
      head: found?.head ?? "",
      branch: found?.branch,
      locked: found?.locked ?? false,
      prunable: found?.prunable ?? false,
      strategy: stored?.strategy,
      registered: Boolean(stored),
      primary,
      current,
      temporary: temporary(directory),
      sessions,
    }
    if (!found || found.prunable) {
      entries.push({ ...shared, size: 0, sizePartial: !found, activity: sessionActivity || undefined })
      continue
    }
    const budget = Math.ceil(remaining / Math.max(1, unmeasured--))
    const start = Date.now()
    const [size, changes, divergence, contained, activity] = await Promise.all([
      measure(directory, start + budget, skip).then((result) => {
        remaining = Math.max(0, remaining - (Date.now() - start))
        return result
      }),
      pending(directory),
      base && !primary ? diverge(directory, base) : undefined,
      base && !primary ? git(directory, ["merge-base", "--is-ancestor", "HEAD", base]) : undefined,
      lastActivity(directory),
    ])
    entries.push({
      ...shared,
      ...size,
      changes,
      ...divergence,
      merged:
        !primary &&
        Boolean(contained?.exit === 0 || (found.branch && (gone.has(found.branch) || mergedPRs.has(found.branch)))),
      activity: Math.max(activity ?? 0, sessionActivity) || undefined,
    })
  }
  return { root, base, worktrees: entries }
}

/** Inventory for this machine, seeded from server registrations and the two-level managed directory. */
export async function collectAll(input: {
  cwd: string
  home: string
  data: string
  active: ReadonlySet<string> | undefined
  projects: ReadonlyArray<{
    canonical: string
    sandboxes: ReadonlyArray<string>
    registered: ReadonlyArray<Registration>
  }>
  sessions: ReadonlyArray<Session>
}) {
  const seeds = new Set<string>()
  const registrations = new Map<string, Registration>()
  const fallback = new Map<string, string>()
  for (const project of input.projects) {
    const repository = await canonical(project.canonical)
    seeds.add(repository)
    for (const directory of project.sandboxes) seeds.add(directory)
    for (const entry of project.registered) {
      const directory = await canonical(entry.directory)
      seeds.add(directory)
      if (!registrations.get(directory)?.strategy) registrations.set(directory, { ...entry, directory })
      fallback.set(directory, repository)
    }
  }

  const warnings: string[] = []
  async function children(directory: string) {
    try {
      return (await readdir(directory, { withFileTypes: true })).filter((entry) => entry.isDirectory())
    } catch (error) {
      if (!(error instanceof Error && "code" in error && error.code === "ENOENT"))
        warnings.push(`Could not read ${directory}`)
      return []
    }
  }
  for (const managed of [path.join(input.home, ".red", "worktrees"), path.join(input.data, "worktree")]) {
    for (const repo of await children(managed)) {
      const bucket = path.join(managed, repo.name)
      for (const tree of await children(bucket)) seeds.add(path.join(bucket, tree.name))
    }
  }

  const groups = new Map<string, GitEntry[]>()
  const owners = new Map<string, string>()
  const search = async (directory: string) => {
    if (owners.has(directory)) return
    const entries = await gitEntriesAt(directory)
    if (!entries.length) return
    const root = entries[0].directory
    groups.set(root, entries)
    for (const entry of entries) owners.set(entry.directory, root)
  }
  for (const directory of seeds) await search(directory)
  // Sessions can outlive project registration. Probe their distinct directories only when
  // they aren't already accounted for by a known checkout.
  const checkoutOf = (directory: string) => {
    for (let current = directory; ; current = path.dirname(current)) {
      if (owners.has(current)) return current
      if (current === path.dirname(current)) return undefined
    }
  }
  const sessionPaths = new Map<string, string>()
  for (const directory of new Set(input.sessions.map((session) => session.directory))) {
    const resolved = await canonical(directory)
    sessionPaths.set(directory, resolved)
    if (!checkoutOf(resolved)) await search(resolved)
  }

  const registeredByRoot = new Map<string, Registration[]>()
  for (const [directory, entry] of registrations) {
    const root = owners.get(directory) ?? fallback.get(directory)!
    // The primary checkout isn't reclaimable, even if the repository is currently offline.
    if (directory === root || (!owners.has(directory) && !entry.strategy)) continue
    const registered = registeredByRoot.get(root) ?? []
    registered.push(entry)
    registeredByRoot.set(root, registered)
    if (!groups.has(root)) groups.set(root, [])
    owners.set(directory, root)
  }
  const directories = [...owners.keys()].sort((a, b) => b.length - a.length)
  const sessionsByRoot = new Map<string, Session[]>()
  for (const session of input.sessions) {
    const directory = sessionPaths.get(session.directory)!
    const checkout = checkoutOf(directory)
    if (!checkout) continue
    const root = owners.get(checkout)!
    const sessions = sessionsByRoot.get(root) ?? []
    sessions.push({ ...session, directory })
    sessionsByRoot.set(root, sessions)
  }

  const cwd = await canonical(input.cwd)
  const skip = new Set(directories)
  const worktrees = []
  let reclaimableBytes = 0
  let reclaimablePartial = false
  for (const [repository, gitEntries] of groups) {
    const result = await inspect(
      {
        cwd,
        registered: registeredByRoot.get(repository) ?? [],
        sessions: sessionsByRoot.get(repository) ?? [],
      },
      gitEntries,
      skip,
      input.active,
    )
    for (const entry of result.worktrees) {
      // A parent folder containing another checkout cannot be reclaimed independently.
      const candidate =
        input.active !== undefined &&
        removable(entry, { merged: true }) &&
        !directories.some((other) => other !== entry.directory && contains(entry.directory, other))
      if (candidate) {
        reclaimableBytes += entry.size
        reclaimablePartial ||= entry.sizePartial
      }
      worktrees.push({ ...entry, repository, reclaimable: candidate })
    }
  }
  if (!input.active) warnings.push("Live session activity is unavailable; reclaimable space could not be estimated.")
  return { worktrees, reclaimableBytes: input.active ? reclaimableBytes : null, reclaimablePartial, warnings }
}

/**
 * Whether `clean` may remove an entry: a registered Git worktree other than the primary checkout, with no
 * recent session, lock or uncommitted change, that is merged or last active before `cutoff`. A worktree
 * whose directory is gone is pruned instead.
 */
export function removable(entry: Entry, input: { merged: boolean; cutoff?: number }) {
  return (
    entry.registered &&
    entry.strategy === "git" &&
    !entry.primary &&
    !entry.current &&
    !entry.locked &&
    !entry.prunable &&
    entry.changes !== undefined &&
    entry.changes.tracked + entry.changes.untracked === 0 &&
    ((input.merged && entry.merged === true) ||
      (input.cutoff !== undefined && entry.activity !== undefined && entry.activity < input.cutoff))
  )
}

/**
 * Prunes stale Git registrations, removes each candidate through `remove`, then deletes the branches of the
 * merged worktrees that were removed. Rejects before removing anything when the prune fails.
 */
export async function clean(input: {
  readonly root?: string
  readonly candidates: ReadonlyArray<Entry>
  readonly prunable: ReadonlyArray<Entry>
  readonly remove: (entry: Entry) => Promise<unknown>
  readonly refresh: () => Promise<unknown>
}) {
  const root = input.root
  if (input.prunable.length && root) {
    const pruned = await git(root, ["worktree", "prune"], true)
    if (pruned.exit !== 0) throw new Error(`Could not prune Git registrations: ${pruned.error.trim()}`)
    await input.refresh()
  }
  // Sequential: concurrent removals would contend for the repository's worktree administration files.
  const outcomes: ({ entry: Entry; removed: true } | { entry: Entry; removed: false; error: unknown })[] = []
  for (const entry of input.candidates) {
    outcomes.push(
      await input.remove(entry).then(
        () => ({ entry, removed: true as const }),
        (error: unknown) => ({ entry, removed: false as const, error }),
      ),
    )
  }
  const failed: { branch: string; error: string }[] = []
  for (const outcome of outcomes) {
    const branch = outcome.entry.branch
    if (!root || !outcome.removed || !outcome.entry.merged || !branch) continue
    const deleted = await git(root, ["branch", "-D", branch], true)
    if (deleted.exit !== 0) failed.push({ branch, error: deleted.error.trim() })
  }
  return {
    removed: outcomes.flatMap((outcome) => (outcome.removed ? [outcome.entry] : [])),
    kept: outcomes.flatMap((outcome) => (outcome.removed ? [] : [{ entry: outcome.entry, error: outcome.error }])),
    /** Branches of removed merged worktrees that Git refused to delete. */
    branches: failed,
  }
}

/** The one-word state of a worktree: missing directory, unknown, dirty, merged or clean. */
export function state(entry: Entry) {
  if (entry.prunable) return "missing"
  if (entry.changes === undefined) return "unknown"
  if (entry.changes.tracked + entry.changes.untracked > 0) return "dirty"
  if (entry.merged) return "merged"
  return "clean"
}

/** The measured size, marked `≥` when the walk stopped at its deadline, or undefined when not measured. */
export function size(entry: Entry) {
  if (!entry.changes) return undefined
  return `${entry.sizePartial ? "≥" : ""}${bytes(entry.size)}`
}

/** A compact row summary such as `dirty 3 · tmp · 12M · 2d ago`, for pickers that show one line per worktree. */
export function summary(entry: Entry, now: number) {
  const pending = entry.changes ? entry.changes.tracked + entry.changes.untracked : 0
  return [
    state(entry) === "dirty" ? `dirty ${pending}` : state(entry),
    entry.temporary ? "tmp" : undefined,
    entry.locked ? "locked" : undefined,
    size(entry),
    entry.activity === undefined ? undefined : `${age(now - entry.activity)} ago`,
  ]
    .filter((part) => part !== undefined)
    .join(" · ")
}

/** Elapsed milliseconds as the largest whole unit: `45s`, `12m`, `3h`, `5d`, `8w`. */
export function age(elapsed: number) {
  const seconds = Math.max(0, Math.floor(elapsed / 1000))
  if (seconds < 60) return `${seconds}s`
  if (seconds < 3_600) return `${Math.floor(seconds / 60)}m`
  if (seconds < 86_400) return `${Math.floor(seconds / 3_600)}h`
  if (seconds < 1_209_600) return `${Math.floor(seconds / 86_400)}d`
  return `${Math.floor(seconds / 604_800)}w`
}

export function parse(output: string): GitEntry[] {
  return output
    .split(output.includes("\0") ? "\0\0" : /\r?\n\r?\n/)
    .map((record) => record.split(output.includes("\0") ? "\0" : /\r?\n/))
    .filter((lines) => lines[0]?.startsWith("worktree "))
    .map((lines) => {
      const value = (key: string) => lines.find((line) => line.startsWith(`${key} `))?.slice(key.length + 1)
      const branch = value("branch")
      return {
        directory: value("worktree") ?? "",
        head: value("HEAD") ?? "",
        branch: branch?.replace(/^refs\/heads\//, ""),
        locked: lines.some((line) => line === "locked" || line.startsWith("locked ")),
        prunable: lines.some((line) => line === "prunable" || line.startsWith("prunable ")),
      }
    })
}

async function defaultBranch(root: string) {
  const remote = await git(root, ["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
  if (remote.exit === 0 && remote.output.trim()) return remote.output.trim()
  const candidates = ["origin/main", "origin/master", "main", "master"]
  const present = await Promise.all(
    candidates.map(async (branch) => (await git(root, ["rev-parse", "--verify", "--quiet", branch])).exit === 0),
  )
  return candidates.find((_, index) => present[index])
}

async function goneBranches(root: string) {
  const result = await git(root, ["for-each-ref", "--format=%(refname:short)\t%(upstream:track)", "refs/heads"])
  return new Set(
    result.output.split("\n").flatMap((line) => {
      const [branch, track] = line.split("\t")
      return branch && track?.includes("gone") ? [branch] : []
    }),
  )
}

async function mergedPullRequests(root: string) {
  if (!Bun.which("gh")) return new Set<string>()
  const child = Bun.spawn(
    ["gh", "pr", "list", "--state", "merged", "--limit", "200", "--json", "headRefName", "--jq", ".[].headRefName"],
    {
      cwd: root,
      stdin: "ignore",
      stdout: "pipe",
      stderr: "ignore",
      timeout: 10_000,
      windowsHide: true,
    },
  )
  const [output, exit] = await Promise.all([new Response(child.stdout).text(), child.exited])
  return new Set(exit === 0 ? output.split("\n").filter(Boolean) : [])
}

export async function pending(directory: string) {
  const result = await git(directory, ["status", "--porcelain", "--untracked-files=normal"])
  if (result.exit !== 0) return undefined
  const lines = result.output.split("\n").filter(Boolean)
  const untracked = lines.filter((line) => line.startsWith("??")).length
  return { tracked: lines.length - untracked, untracked }
}

async function diverge(directory: string, base: string) {
  const result = await git(directory, ["rev-list", "--left-right", "--count", `${base}...HEAD`])
  const [behind, ahead] = result.output.trim().split(/\s+/).map(Number)
  if (result.exit !== 0 || !Number.isFinite(ahead) || !Number.isFinite(behind)) return {}
  return { ahead, behind }
}

async function lastActivity(directory: string) {
  const pointer = await Bun.file(path.join(directory, ".git"))
    .text()
    .catch(() => "")
  const gitdir = pointer.match(/^gitdir:\s*(.+?)\s*$/m)?.[1]
  const resolvedGitDir = gitdir ? path.resolve(directory, gitdir) : path.join(directory, ".git")
  // Guard against partial/incomplete `.git` directories (e.g. half-initialized or corrupted worktrees).
  const hasHead = await stat(path.join(resolvedGitDir, "HEAD"))
    .then((info) => info.isFile())
    .catch(() => false)
  if (!hasHead) return undefined
  const result = await git(directory, ["log", "-1", "--format=%ct"])
  const commit = Number(result.output.trim()) * 1000
  const index = await stat(path.join(resolvedGitDir, "index"))
    .then((info) => info.mtimeMs)
    .catch(() => 0)
  return Math.max(Number.isFinite(commit) ? commit : 0, index) || undefined
}

async function measure(
  directory: string,
  deadline: number,
  skip: ReadonlySet<string>,
): Promise<{ size: number; sizePartial: boolean }> {
  let size = 0
  let sizePartial = false
  const pending = [directory]
  while (pending.length) {
    if (Date.now() >= deadline) return { size, sizePartial: true }
    const current = pending.pop()!
    try {
      for await (const child of await opendir(current)) {
        if (Date.now() >= deadline) return { size, sizePartial: true }
        const target = path.join(current, child.name)
        if (skip.has(target)) continue
        if (child.isDirectory()) pending.push(target)
        else {
          const info = await lstat(target).catch(() => undefined)
          if (!info) sizePartial = true
          else if (info.nlink === 1) size += info.size
        }
      }
    } catch {
      sizePartial = true
    }
  }
  return { size, sizePartial }
}

export function contains(parent: string, child: string) {
  const relative = path.relative(parent, child)
  return relative === "" || (relative !== ".." && !relative.startsWith(`..${path.sep}`) && !path.isAbsolute(relative))
}

export async function canonical(directory: string) {
  return realpath(directory).catch(() => path.resolve(directory))
}

export async function git(directory: string, args: string[], write = false) {
  const child = Bun.spawn(["git", "-C", directory, ...args], {
    stdin: "ignore",
    stdout: "pipe",
    stderr: "pipe",
    windowsHide: true,
    env: {
      ...Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.toUpperCase().startsWith("GIT_"))),
      GIT_OPTIONAL_LOCKS: write ? "1" : "0",
    },
  })
  const [output, error, exit] = await Promise.all([
    new Response(child.stdout).text(),
    new Response(child.stderr).text(),
    child.exited,
  ])
  return { output, error, exit }
}

export function bytes(value: number) {
  const units = ["B", "K", "M", "G", "T"]
  const exponent = Math.min(units.length - 1, Math.max(0, Math.floor(Math.log(Math.max(value, 1)) / Math.log(1024))))
  const scaled = value / 1024 ** exponent
  return `${exponent > 0 && scaled < 10 ? scaled.toFixed(1) : Math.round(scaled)}${units[exponent]}`
}
