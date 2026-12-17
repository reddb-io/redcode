import { describe, expect, test } from "bun:test"
import { ClientError } from "@opencode/client/promise"
import type { Worker } from "@opencode/schema/worker"
import { mkdtemp, rm, writeFile, readFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import { decompose, draft } from "../src/task-planner"
import { createPlans } from "../src/worker-plans"
import { buildTasks, redistribute, type Generate } from "../src/worker-plan-model"
import * as git from "../src/worker-plan-git"

const workers = ["alpha", "beta"]

const proposed = [
  { wave: 1, worker: "alpha", specialty: "Development", instruction: "Implement the API." },
  { wave: 1, worker: "beta", specialty: "Test", instruction: "Write independent tests." },
  { wave: 2, worker: "alpha", specialty: "Docs", instruction: "Document the integrated contract." },
]
const proposal = (tasks = proposed) => JSON.stringify({ strategy: "Divide ownership", tasks })

test("model responses cannot invent workers, skip waves or rewrite approved tasks", () => {
  const p = draft(
    { workers, directory: "/repo", prompt: "Build search", check: "git", planner: "default" },
    "abc",
    "main",
  )
  expect(p.state).toBe("planning")
  expect(p.tasks).toHaveLength(0)
  const invalid = [
    { worker: "alien" },
    { worker: "beta" },
    { wave: 2 },
    { instruction: " " },
    { command: "outside" },
    { specialty: "" },
  ]
  for (const changes of invalid) {
    const first = { ...proposed[0]!, ...changes }
    expect(() => buildTasks(p, proposal([first, ...proposed.slice(1)]))).toThrow()
  }
  const { tasks } = buildTasks(p, proposal())
  expect(tasks[2]!.dependsOn).toEqual(["step_1", "step_2"])
  const move = (id: string, worker: string) => JSON.stringify({ strategy: "Rebalance", assignments: [{ id, worker }] })
  expect(() => redistribute({ ...p, tasks }, 2, move("step_1", "alpha"))).toThrow()
  expect(() => redistribute({ ...p, tasks }, 2, move("step_3", "alien"))).toThrow()
  expect(() =>
    redistribute({ ...p, tasks }, 2, move("step_3", "beta").replace('"beta"', '"beta","instruction":"new scope"')),
  ).toThrow()
  const next = redistribute({ ...p, tasks }, 2, move("step_3", "beta"))
  expect(next.tasks[2]).toEqual({ ...tasks[2], worker: "beta" })
  expect(next.tasks.slice(0, 2)).toEqual(tasks.slice(0, 2))
})

test("the model sees only project metadata and results, with reviewed correction after a failed check", async () => {
  await using f = await fixture()
  await Bun.write(path.join(f.directory, "module.ts"), "// private_test_content_123\n")
  await Bun.write(path.join(f.directory, "secret.ts"), "// excluded\n")
  cmd(f.directory, "add", ".")
  cmd(f.directory, "commit", "-qm", "fixture sources")
  for (const w of workers) cmd(path.join(f.root, w), "fetch", "origin")
  const prompts: string[] = []
  const replies = [
    "{}",
    proposal(),
    JSON.stringify({ strategy: "Use QA for documentation", assignments: [{ id: "step_3", worker: "beta" }] }),
    proposal([{ wave: 1, worker: "alpha", specialty: "Repair", instruction: "Restore expected output." }]),
  ]
  const planner = f.coordinator(async (_dir, model, prompt) => {
    expect(model).toBe("selected/model")
    prompts.push(prompt)
    return replies.shift()!
  })
  const input = { ...f.input, planner: "selected/model", prompt: "Add a single feature", check: "bun test" as const }
  const initial = await planner.create(input)
  const get = () => planner.review(initial.id)
  await expect(planner.advance(initial.id, action(initial, "run"))).rejects.toThrow()
  await planner.tick("planning")
  const plan = await get()
  expect(plan.state).toBe("draft")
  expect(prompts).toHaveLength(2)
  expect(prompts[0]).toContain("module.ts")
  expect(prompts[0]).not.toContain("private_test_content_123")
  expect(prompts[0]).not.toContain("secret.ts")
  expect(f.batches.size).toBe(0)
  await planner.advance(plan.id, action(plan, "run"))
  await planner.tick()
  await f.complete(1, [
    ["value.ts", "export const value=0\n"],
    [
      "value.test.ts",
      'import {test,expect} from "bun:test"\nimport {value} from "./value"\ntest("value",()=>expect(value).toBe(1))\n',
    ],
  ])
  await planner.tick()
  expect((await get()).state).toBe("planning")
  await planner.tick()
  expect(prompts[2]).toContain("Done")
  expect((await get()).tasks[2]!.worker).toBe("beta")
  await planner.tick()
  await f.complete(2, [["contract.md", "value should be one\n"]])
  await planner.tick()
  await planner.tick()
  const failed = await get()
  expect(failed.state).toBe("failed")
  expect(failed.verification).toContain("bun test failed")
  await planner.advance(plan.id, action(failed, "repair"))
  await planner.tick()
  const updated = await get()
  expect(prompts[3]).toContain("bun test failed")
  expect(updated.state).toBe("draft")
  expect(updated.tasks[3]!.dependsOn).toEqual(["step_3"])
  expect(f.batches.size).toBe(2)
  await planner.advance(plan.id, action(updated, "run"))
  await planner.tick()
  await f.complete(3, [["value.ts", "export const value=1\n"]])
  await planner.tick()
  await planner.tick()
  const review = await get()
  expect(review.state).toBe("review")
  expect(review.changes).toContain("value=1")
  expect(review.verification).toContain("bun test passed")
  expect(replies).toHaveLength(0)
}, 120000)

test("two invalid proposals fail without silently falling back to rules", async () => {
  await using f = await fixture()
  let calls = 0
  const planner = f.coordinator(async () => {
    calls++
    return "invalid"
  })
  const p = await planner.create({ ...f.input, planner: "default" })
  await planner.tick()
  expect((await planner.review(p.id)).state).toBe("failed")
  expect(calls).toBe(2)
  expect(f.batches.size).toBe(0)
})

describe("Task Planner", () => {
  test("divides a single goal, balances parallel steps and binds the next wave", () => {
    const auto = decompose("Build a dashboard", workers)
    expect(auto).toHaveLength(2)
    expect(auto[0]!.instruction).not.toBe(auto[1]!.instruction)
    const tasks = decompose("Build || Test -> Document", workers)
    expect(tasks.map((t) => [t.worker, t.wave, t.dependsOn])).toEqual([
      ["alpha", 1, []],
      ["beta", 1, []],
      ["alpha", 2, ["step_1", "step_2"]],
    ])
    expect(() => decompose("Update", ["alpha", "alpha"])).toThrow()
    expect(() => decompose(" ", workers)).toThrow()
    expect(() => decompose("a;".repeat(25), workers)).toThrow()
  })
})

function cmd(directory: string, ...args: string[]) {
  const child = Bun.spawnSync(
    ["git", "-c", "user.name=Redcode", "-c", "user.email=lab@example.org", "-c", "commit.gpgSign=false", ...args],
    { cwd: directory },
  )
  if (child.exitCode) throw new Error(child.stderr.toString())
  return child.stdout.toString().trim()
}
async function fixture() {
  const root = await mkdtemp(path.join(tmpdir(), "rc-plan-"))
  const directory = path.join(root, "project")
  cmd(root, "init", "-q", "-b", "main", directory)
  cmd(directory, "config", "core.autocrlf", "false")
  await Bun.write(path.join(directory, "base.txt"), "initial\n")
  cmd(directory, "add", ".")
  cmd(directory, "commit", "-qm", "base")
  const base = cmd(directory, "rev-parse", "HEAD")
  const tree = await git.tree(directory, base)
  const input: Worker.PlanInput = { workers, directory, prompt: "Implement || Test -> Document", check: "git" }
  const config: Worker.Config = {
    workers: workers.map((id) => {
      const dir = path.join(root, id)
      cmd(root, "clone", "--quiet", directory, dir)
      cmd(dir, "config", "core.autocrlf", "false")
      return { id, kind: "local" as const, tags: [], directories: [dir] }
    }),
  }
  const batches = new Map<string, { config: Worker.Config; manifest: Worker.Manifest; report?: Worker.Report }>()
  const signal = new AbortController().signal
  const workspace = (w: Worker.Registration, request: Worker.PlanWorkspace) =>
    git.workspace(path.join(root, w.id + "-data"), request)
  const coordinator = (generate?: Generate, checkout = workspace) =>
    createPlans(root, {
      generate,
      signal,
      registry: async () => config,
      workspace: checkout,
      write: (file, body) => writeFile(file, JSON.stringify(body)),
      accepted: async (id) => batches.has(id),
      submit: async (id, config, manifest) => {
        if (batches.has(id)) throw new Error("Duplicate dispatch.")
        batches.set(id, { config, manifest })
      },
      batch: async (id) => ({ id, createdAt: "today", observing: false, ...batches.get(id)! }),
    })
  const complete = async (wave: number, files: [string, string][]) => {
    const batch = Array.from(batches.values())[wave - 1]!
    if (!batch) throw new Error((await coordinator().list())[0]!.summary)
    const tasks = await Promise.all(
      batch.manifest.tasks.map(async (task, i) => {
        const directory = batch.config.workers[i]!.directories[0]!
        const [name, body] = files[i]!
        await writeFile(path.join(directory, name), body)
        return {
          id: task.id,
          worker: task.worker,
          state: "succeeded" as const,
          directory,
          leaseReleased: true,
          sessionID: "session_" + i,
          text: "Done",
        }
      }),
    )
    batch.report = { fingerprint: "fixture", tasks }
    return tasks.map((t) => t.directory)
  }
  const read = (dir: string, file: string) => readFile(path.join(dir, file), "utf8")
  return {
    root,
    input,
    directory,
    base,
    tree,
    batches,
    workspace,
    coordinator,
    complete,
    read,
    async [Symbol.asyncDispose]() {
      await rm(root, { recursive: true, force: true, maxRetries: 3, retryDelay: 100 })
    },
  }
}
const action = (p: Worker.Plan, action: Worker.PlanAction["action"]) => ({
  action,
  revision: p.revision,
  head: p.head ?? p.base,
})

test("recovers a lost checkout response without replaying the wave", async () => {
  await using f = await fixture()
  const attempts = { prepare: 0, collect: 0, discard: 0 }
  const planner = f.coordinator(undefined, async (worker, request) => {
    const checkout = await f.workspace(worker, request)
    if (worker.id === "beta" && ++attempts[request.operation] === 1)
      throw new ClientError("Transport", { cause: Object.assign(new Error("Socket closed"), { code: "ECONNRESET" }) })
    return checkout
  })
  const plan = await planner.create(f.input)
  await planner.advance(plan.id, action(plan, "run"))
  await planner.tick()
  expect(f.batches.size).toBe(1)
  await f.complete(1, [["implementation", "done\n"], ["coverage", "passed\n"]])
  await planner.tick()
  expect(attempts).toEqual({ prepare: 2, collect: 2, discard: 1 })
  expect(f.batches.size).toBe(1)
  expect((await planner.review(plan.id)).state).toBe("running")
}, 30_000)

test("bounds checkout retries and never retries a rejected assignment", async () => {
  await using f = await fixture()
  for (const reason of ["Transport", "UnexpectedStatus"] as const) {
    let attempts = 0
    const planner = f.coordinator(undefined, async (worker) => {
      if (worker.id !== "beta") return { directory: worker.directories[0]! }
      attempts++
      throw new ClientError(reason, { cause: Object.assign(new Error("Socket closed"), { code: "ECONNRESET" }) })
    })
    const plan = await planner.create(f.input)
    await planner.advance(plan.id, action(plan, "run"))
    await planner.tick()
    expect((await planner.review(plan.id)).state).toBe("failed")
    expect(attempts).toBe(reason === "Transport" ? 3 : 1)
    expect(f.batches.size).toBe(0)
  }
}, 30_000)

test("recovers an admitted wave without replay, synchronizes its tree, guards Agent Review and applies once", async () => {
  await using f = await fixture()
  const planner = f.coordinator()
  const plan = await planner.create(f.input)
  const id = plan.id
  expect(f.batches.size).toBe(0)
  await planner.advance(id, action(plan, "run"))
  const record = path.join(f.root, "plans", id, "state.json")
  const prior = await readFile(record)
  await planner.tick()
  await f.complete(1, [
    ["implementation", "done\n"],
    ["coverage", "passed\n"],
  ])
  // Recreate the power-loss window after writing the batch receipt.
  await writeFile(record, prior)
  const restarted = f.coordinator()
  await restarted.tick()
  expect(f.batches.size).toBe(1)
  await restarted.tick()
  await restarted.tick()
  const [checkout] = await f.complete(2, [["usage", "ready\n"]])
  expect(await f.read(checkout!, "implementation")).toBe("done\n")
  expect(await f.read(checkout!, "coverage")).toBe("passed\n")
  await restarted.tick()
  await restarted.tick()
  const review = await restarted.review(id)
  expect(review.state).toBe("review")
  expect(review.changes).toContain("usage")
  expect((await restarted.list())[0]?.changes).toBeUndefined()
  expect(cmd(f.directory, "rev-parse", "HEAD")).toBe(f.base)
  const approval = action(review, "apply")
  await expect(restarted.advance(id, { ...approval, head: f.base })).rejects.toThrow("changed")
  await expect(restarted.advance(id, { ...approval, revision: 1 })).rejects.toThrow("changed")
  const extra = path.join(f.directory, "untracked")
  await Bun.write(extra, "keep")
  await expect(restarted.advance(id, approval)).rejects.toThrow("local changes")
  await rm(extra)
  expect((await restarted.advance(id, approval)).state).toBe("applied")
  expect(cmd(f.directory, "rev-parse", "HEAD")).toBe(review.head!)
  await expect(restarted.advance(id, approval)).rejects.toThrow("changed")
}, 90000)

test("overlapping edits wait for a resolution and the resolved candidate must pass checks", async () => {
  await using f = await fixture()
  const planner = f.coordinator()
  const plan = await planner.create({ ...f.input, prompt: "First || Second" })
  await planner.advance(plan.id, action(plan, "run"))
  await planner.tick()
  await f.complete(1, [
    ["base.txt", "first\n"],
    ["base.txt", "second\n"],
  ])
  await planner.tick()
  const conflict = await planner.review(plan.id)
  expect(conflict.state).toBe("conflict")
  expect(conflict.conflicts).toEqual(["base.txt"])
  expect(await f.read(f.directory, "base.txt")).toBe("initial\n")
  await expect(planner.advance(plan.id, action(conflict, "apply"))).rejects.toThrow()
  await planner.advance(plan.id, action(conflict, "theirs"))
  await planner.tick()
  await planner.tick()
  const review = await planner.review(plan.id)
  expect(review.state).toBe("review")
  expect(review.changes).toContain("+second")
  expect(await f.read(f.directory, "base.txt")).toBe("initial\n")
  cmd(f.directory, "switch", "-qc", "another")
  await expect(planner.advance(plan.id, action(review, "apply"))).rejects.toThrow("Target changed")
}, 90000)

test("rejects missing Git objects, retains changed worktrees and blocks a failing candidate", async () => {
  await using f = await fixture()
  const plan = draft(f.input, f.base, "main")
  const req = {
    plan: plan.id,
    task: "step_1",
    base: f.base,
    tree: f.tree,
    directory: f.directory,
    operation: "prepare" as const,
  }
  await expect(git.workspace(f.root, { ...req, base: "1".repeat(40) })).rejects.toThrow("base commit")
  const { directory } = await git.workspace(f.root, req)
  await git.workspace(f.root, { ...req, operation: "collect" })
  await Bun.write(path.join(directory, "base.txt"), "later\n")
  await expect(git.workspace(f.root, { ...req, operation: "discard" })).rejects.toThrow("Keeping")
  expect(await f.read(directory, "base.txt")).toBe("later\n")
  const planner = f.coordinator()
  const p = await planner.create({ ...f.input, prompt: "One || Two", check: "bun test" })
  await planner.advance(p.id, action(p, "run"))
  await planner.tick()
  await f.complete(1, [
    ["broken.test.ts", 'import {test,expect} from "bun:test"\ntest("fails",()=>expect(1).toBe(2))\n'],
    ["docs", "text\n"],
  ])
  await planner.tick()
  await planner.tick()
  const failed = await planner.review(p.id)
  expect(failed.state).toBe("failed")
  expect(failed.verification).toContain("bun test failed")
  await expect(planner.advance(p.id, action(failed, "apply"))).rejects.toThrow()
  expect(cmd(f.directory, "rev-parse", "HEAD")).toBe(f.base)
}, 90000)
