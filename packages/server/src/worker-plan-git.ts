import { mkdir, realpath, readFile, writeFile, unlink } from "node:fs/promises"
import { randomUUID } from "node:crypto"
import path from "node:path"
import type { Worker } from "@opencode/schema/worker"
import { sameDirectory } from "@opencode/util/path"

const digest = /^[0-9a-f]{40}(?:[0-9a-f]{24})?$/
const identity = ["-c", "user.name=Redcode", "-c", "user.email=worker@redcode.local", "-c", "commit.gpgSign=false"]
const limit = 8 * 1024 * 1024

async function launch(directory: string, argv: string[], input?: string, env?: Record<string, string>) {
  const child = Bun.spawn(argv, {
    cwd: directory,
    stdin: input === undefined ? "ignore" : new TextEncoder().encode(input),
    stdout: "pipe",
    stderr: "pipe",
    env: { ...process.env, GIT_TERMINAL_PROMPT: "0", ...env },
  })
  const timer = setTimeout(() => child.kill(), 120_000)
  try {
    const [code, out, err] = await Promise.all([
      child.exited,
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
    ])
    return { code, out, err }
  } finally {
    clearTimeout(timer)
  }
}

async function git(directory: string, args: string[], input?: string, env?: Record<string, string>) {
  const result = await launch(directory, ["git", ...identity, ...args], input, env)
  if (result.code) throw new Error("Git " + args[0] + " failed. " + result.err.trim().slice(0, 350))
  return result.out
}
const ref = async (dir: string, key = "HEAD") => (await git(dir, ["rev-parse", "--verify", key])).trim()
export const tree = (dir: string, commit: string) => ref(dir, commit + "^{tree}")
// Read only the pinned tree, never untracked files, environment values or file bodies.
export async function projectMap(dir: string, head: string, goal: string) {
  const names = (await git(dir, ["ls-tree", "-r", "-z", "--name-only", head])).split("\0").filter(Boolean)
  const terms = new Set(
    goal
      .toLowerCase()
      .match(/[a-z0-9]{4,}/g)
      ?.slice(0, 32),
  )
  const ranked = names
    .filter(
      (name) =>
        name.length < 200 &&
        !/(^|\/)(vendor|dist|node_modules|target|generated|\.git|\.env[^/]*)(\/|$)|credential|secret|password|private.key/i.test(
          name,
        ) &&
        /\.(?:[cm]?[tj]sx?|rs|go|java|py|rb|cpp|c|h|kt|swift|md|cs|vue|svelte)$|(?:^|\/)(?:package\.json|Dockerfile|Makefile|Cargo\.toml|pyproject\.toml|go\.mod)$/.test(
          name,
        ),
    )
    .map((name) => ({
      name,
      score: name
        .toLowerCase()
        .split(/[^a-z0-9]+/)
        .filter((term) => terms.has(term)).length,
    }))
    .sort((a, b) => b.score - a.score || a.name.length - b.name.length)
  const files: string[] = []
  let bytes = 0
  for (const item of ranked) {
    bytes += Buffer.byteLength(item.name)
    if (bytes > 6000 || files.length >= 100) break
    files.push(item.name)
  }
  return { tracked: names.length, files }
}

export async function target(dir: string) {
  if (!path.isAbsolute(dir)) throw new Error("Enter an absolute checkout path.")
  const actual = await realpath(dir)
  const root = await realpath((await git(actual, ["rev-parse", "--show-toplevel"])).trim())
  if (!sameDirectory(root, actual)) throw new Error("Choose the root of the target checkout.")
  if ((await git(root, ["status", "--porcelain", "--untracked-files=normal"])).trim())
    throw new Error("Commit or set aside local changes before running a plan.")
  return {
    base: await ref(root),
    branch: (await git(root, ["symbolic-ref", "--short", "HEAD"])).trim(),
    directory: root,
  }
}

export async function difference(dir: string, from: string, to?: string) {
  const patch = await git(dir, [
    "diff",
    "--binary",
    "--full-index",
    "--no-ext-diff",
    "--no-textconv",
    from,
    ...(to ? [to] : ["--cached"]),
    "--",
  ])
  if (Buffer.byteLength(patch) > limit) throw new Error("Combined changes exceed the 8 MiB transfer limit.")
  return patch
}

async function changes(dir: string, base: string) {
  const temporary = path.join((await git(dir, ["rev-parse", "--absolute-git-dir"])).trim(), "redcode-" + randomUUID())
  const env = { GIT_INDEX_FILE: temporary }
  try {
    await git(dir, ["read-tree", base], undefined, env)
    await git(dir, ["add", "-A", "--", "."], undefined, env)
    return (await git(dir, ["write-tree"], undefined, env)).trim()
  } finally {
    await unlink(temporary).catch(() => undefined)
  }
}

export async function workspace(root: string, request: Worker.PlanWorkspace): Promise<Worker.PlanCheckout> {
  const { plan, task, base, operation, patch, tree: expected } = request
  if (!/^plan-[a-f0-9-]{36}$/.test(plan) || !/^step_\d+$/.test(task) || !digest.test(base) || !digest.test(expected))
    throw new Error("Invalid plan checkout identity.")
  const source = await realpath(request.directory)
  const parent = path.join(root, "checkouts", plan)
  const directory = path.join(parent, task)
  const marker = path.join(parent, task + ".json")
  const key = JSON.stringify([source, base, expected])
  if (operation === "prepare" && !(await Bun.file(marker).exists())) {
    if (patch && Buffer.byteLength(patch) > limit) throw new Error("Incoming changes exceed 8 MiB.")
    if ((await ref(source, base + "^{commit}").catch(() => "")) !== base)
      throw new Error("The worker checkout needs the coordinator's base commit. Fetch it before starting.")
    await mkdir(parent, { recursive: true, mode: 0o700 })
    await git(source, ["worktree", "add", "--detach", directory, base])
    if (patch) await git(directory, ["apply", "--index", "--binary", "-"], patch)
    if ((await git(directory, ["write-tree"])).trim() !== expected)
      throw new Error("Worker tree differs from the planned revision.")
    await writeFile(marker, key, { mode: 0o600, flag: "wx" })
    return { directory }
  }
  if ((await readFile(marker, "utf8")) !== key) throw new Error("The saved worker assignment changed.")
  if (
    !sameDirectory(
      await realpath(directory),
      await realpath((await git(directory, ["rev-parse", "--show-toplevel"])).trim()),
    )
  )
    throw new Error("Checkout identity changed.")
  const result = await changes(directory, base)
  if (operation === "prepare") {
    if (result !== expected) throw new Error("The prepared worktree contains unexpected changes.")
    return { directory }
  }
  if (operation === "discard") {
    if ((await readFile(marker + ".collected", "utf8")) !== result)
      throw new Error("Checkout changed since collection. Keeping the worktree.")
    await git(source, ["worktree", "remove", "--force", directory])
    await unlink(marker)
    await unlink(marker + ".collected")
    return { directory }
  }
  const output = await difference(directory, expected, result)
  await writeFile(marker + ".collected", result, { mode: 0o600 })
  return { directory, patch: output }
}

async function commit(dir: string, index: string, parent: string, title: string) {
  return (await git(dir, ["commit-tree", index, "-p", parent, "-m", title])).trim()
}

export async function integrate(
  dir: string,
  folder: string,
  parent: string,
  artifacts: { id: string; patch: string }[],
  strategy?: "ours" | "theirs",
) {
  const location = path.join(folder, "integration-" + randomUUID())
  await git(dir, ["worktree", "add", "--detach", location, parent])
  try {
    for (const artifact of artifacts) {
      if (!artifact.patch) continue
      const index = path.join(folder, "index-" + randomUUID())
      const env = { GIT_INDEX_FILE: index }
      const incoming = await (async () => {
        try {
          await git(location, ["read-tree", parent], undefined, env)
          await git(location, ["apply", "--cached", "--binary", "-"], artifact.patch, env)
          const snapshot = (await git(location, ["write-tree"], undefined, env)).trim()
          return await commit(location, snapshot, parent, "Worker " + artifact.id)
        } finally {
          await unlink(index).catch(() => undefined)
        }
      })()
      const merged = await launch(location, [
        "git",
        ...identity,
        "merge",
        "--no-edit",
        "--no-ff",
        ...(strategy ? ["-X", strategy] : []),
        incoming,
      ])
      if (merged.code) {
        const conflicts = (await git(location, ["diff", "--name-only", "--diff-filter=U", "-z"]))
          .split("\0")
          .filter(Boolean)
        if (!conflicts.length) throw new Error("Git could not combine " + artifact.id + " with the other tasks.")
        return {
          conflicts,
          head: parent,
          preview: (await git(location, ["diff", "--cc", "--no-ext-diff"])).slice(0, 120000),
        }
      }
    }
    const head = await ref(location)
    await git(dir, ["update-ref", "refs/redcode/plans/" + path.basename(folder), head])
    return { conflicts: [], head, preview: "" }
  } finally {
    // Only this invocation's disposable integration checkout is removed.
    await git(dir, ["worktree", "remove", "--force", location])
  }
}

export async function verify(plan: Worker.Plan, folder: string) {
  const head = plan.head!
  const location = path.join(folder, "verify-" + randomUUID())
  await git(plan.directory, ["worktree", "add", "--detach", location, head])
  try {
    await git(location, ["diff", "--check", plan.base, head, "--"])
    if (plan.check !== "git") {
      const command = plan.check.split(" ")
      const result = await launch(location, command)
      if (result.code !== 0)
        throw new Error(plan.check + " failed (exit " + result.code + "). Review the candidate before retrying.")
    }
    if ((await ref(location)) !== head || (await changes(location, head)) !== (await tree(location, head)))
      throw new Error("Verification changed the candidate worktree.")
    return "Git checks passed" + (plan.check === "git" ? "" : " · " + plan.check + " passed")
  } finally {
    await git(plan.directory, ["worktree", "remove", "--force", location])
  }
}

export async function apply(plan: Worker.Plan) {
  const current = await target(plan.directory)
  if (current.base !== plan.base || current.branch !== plan.branch)
    throw new Error("Target changed since planning. Start a new plan.")
  await git(plan.directory, ["merge", "--ff-only", "--no-overwrite-ignore", plan.head!])
  if ((await ref(plan.directory)) !== plan.head) throw new Error("The reviewed revision was not applied.")
}
