import { ClientError } from "@opencode/client/promise"
import { Worker } from "@opencode/schema/worker"
import { Schema } from "effect"
import { mkdir, readdir } from "node:fs/promises"
import path from "node:path"
import { setTimeout as delay } from "node:timers/promises"
import { isDeepStrictEqual } from "node:util"
import { assignment, draft } from "./task-planner"
import { decide, type Generate } from "./worker-plan-model"
import * as git from "./worker-plan-git"

type Pool = {
  generate?: Generate
  status?: (id: string) => string | undefined
  registry: () => Promise<Worker.Config>
  workspace: (
    worker: Worker.Registration,
    request: Worker.PlanWorkspace,
    signal: AbortSignal,
  ) => Promise<Worker.PlanCheckout>
  accepted: (id: string) => Promise<boolean>
  batch: (id: string) => Promise<Worker.Batch>
  submit: (id: string, config: Worker.Config, manifest: Worker.Manifest) => Promise<void>
  write: (file: string, value: unknown) => Promise<void>
  signal: AbortSignal
}

const waveState = Schema.Struct({
  phase: Schema.optional(Schema.Literals(["initial", "adapt", "repair"])),
  wave: Schema.Int,
  parent: Schema.String,
  strategy: Schema.optional(Schema.Literals(["ours", "theirs"])),
  registry: Worker.Config,
  plan: Worker.Plan,
})
type Run = typeof waveState.Type
const failure = (error: unknown) => (error instanceof Error ? error.message.slice(0, 450) : "Worker operation failed.")
const done = (state: string) => ["succeeded", "failed", "interrupted"].includes(state)

// Only these checkout operations can be repeated against the same pinned assignment.
// A reset may arrive after the worker has already persisted its checkout or patch.
async function transfer(pool: Pool, worker: Worker.Registration, request: Worker.PlanWorkspace) {
  const signal = AbortSignal.any([pool.signal, AbortSignal.timeout(45_000)])
  for (let attempt = 0; ; attempt++) {
    signal.throwIfAborted()
    try {
      return await pool.workspace(worker, request, signal)
    } catch (error) {
      if (
        attempt >= 2 ||
        request.operation === "discard" ||
        !(error instanceof ClientError) ||
        error.reason !== "Transport" ||
        !(error.cause instanceof Error) ||
        !("code" in error.cause) ||
        (error.cause.code !== "ECONNRESET" && error.cause.code !== "EPIPE")
      )
        throw error
      await delay(attempt === 0 ? 250 : 750, undefined, { signal })
    }
  }
}

export function createPlans(root: string, pool: Pool) {
  const plans = path.join(root, "plans")
  const folder = (id: string) => path.join(plans, Schema.decodeUnknownSync(Worker.Name)(id))
  const record = (id: string) => path.join(folder(id), "state.json")
  const read = async (id: string) => {
    const run = Schema.decodeUnknownSync(waveState)(await Bun.file(record(id)).json())
    if (run.plan.id !== id) throw new Error("Plan identity changed.")
    return run
  }
  // Load active IDs once when acquiring the coordinator. Completed reviews can
  // contain large diffs and must not be read on every background tick.
  const active = new Set<string>()
  const planning = new Set<string>()
  let initialized = false
  const save = async (run: Run) => {
    await pool.write(record(run.plan.id), run)
    if (run.plan.state === "running") active.add(run.plan.id)
    else active.delete(run.plan.id)
    if (run.plan.state === "planning") planning.add(run.plan.id)
    else planning.delete(run.plan.id)
    return run.plan
  }
  const busy = new Set<string>()
  const locked = async <T>(id: string, fn: () => Promise<T>) => {
    if (busy.has(id)) throw new Error("Plan is being updated. Refresh before continuing.")
    busy.add(id)
    try {
      return await fn()
    } finally {
      busy.delete(id)
    }
  }
  const list = async () => {
    await mkdir(plans, { recursive: true, mode: 0o700 })
    const ids = (await readdir(plans)).filter((id) => /^plan-[0-9a-f-]{36}$/.test(id))
    const entries: Worker.Plan[] = []
    for (const id of ids) {
      if (!(await Bun.file(record(id)).exists())) continue
      const { changes, ...summary } = (await read(id)).plan
      entries.push(summary)
    }
    return entries.sort((a, b) => b.createdAt.localeCompare(a.createdAt))
  }
  const create = async (input: Worker.PlanInput) => {
    const { directory, base, branch } = await git.target(input.directory)
    const registry = await pool.registry()
    const workers = input.workers.map((id) => {
      const worker = registry.workers.find((w) => w.id === id)
      if (!worker) throw new Error("Select a registered worker.")
      if (worker.directories.length !== 1) throw new Error("Select workers registered with one project checkout each.")
      return worker
    })
    const plan = draft({ ...input, directory }, base, branch)
    if (plan.state === "planning" && !pool.generate) throw new Error("The coordinator has no model service.")
    await mkdir(folder(plan.id), { recursive: true, mode: 0o700 })
    return save({
      wave: 1,
      parent: base,
      registry: { workers },
      plan,
      phase: plan.state === "planning" ? "initial" : undefined,
    })
  }
  const advance = (id: string, input: Worker.PlanAction) =>
    locked(id, async () => {
      const current = await read(id)
      const p = current.plan
      if (input.revision !== p.revision || input.head !== (p.head ?? p.base))
        throw new Error("The reviewed plan changed. Refresh before continuing.")
      const update = (state: Worker.Plan["state"], summary: string) => ({
        ...p,
        revision: p.revision + 1,
        state,
        summary,
      })
      if (input.action === "cancel" && p.state === "draft")
        return save({ ...current, plan: update("cancelled", "Draft cancelled.") })
      if (input.action === "run" && p.state === "draft") {
        const target = await git.target(p.directory)
        if (target.base !== p.base || target.branch !== p.branch)
          throw new Error("The target changed. Create a new plan.")
        return save({ ...current, plan: update("running", "Preparing isolated checkouts…") })
      }
      if (input.action === "apply" && p.state === "review" && p.verification && p.head) {
        await git.apply(p)
        return save({ ...current, plan: update("applied", "Applied the verified candidate.") })
      }
      if ((input.action === "ours" || input.action === "theirs") && p.state === "conflict") {
        return save({
          ...current,
          strategy: input.action,
          plan: { ...update("running", "Resolving conflicting hunks…"), conflicts: [], changes: undefined },
        })
      }
      if (
        input.action === "repair" &&
        p.state === "failed" &&
        p.verification &&
        p.planner &&
        p.planner !== "rules" &&
        !p.repair &&
        p.tasks.length < 24 &&
        p.head
      ) {
        return save({
          ...current,
          phase: "repair",
          plan: { ...update("planning", "Preparing a correction for review…"), repair: true },
        })
      }
      if (input.action === "verify" && (p.state === "verifying" || (p.state === "failed" && p.verification))) {
        return save({
          ...current,
          phase: undefined,
          plan: { ...update("running", "Rechecking the candidate…"), verification: undefined },
        })
      }
      throw new Error("This action is no longer available.")
    })

  const execute = async (current: Run) => {
    const { plan: p, registry, wave, parent } = current
    const id = p.id
    const dir = folder(id)
    const update = (delta: Partial<Worker.Plan>) => ({ ...p, ...delta, revision: p.revision + 1 })
    if (p.state === "planning") {
      const phase = current.phase
      if (!pool.generate || !phase) throw new Error("The coordinator has no model service.")
      const response = await decide({
        generate: pool.generate,
        status: pool.status,
        signal: AbortSignal.any([pool.signal, AbortSignal.timeout(90000)]),
        plan: p,
        registry,
        phase,
        wave,
      }).catch((error) => {
        if (phase !== "adapt") throw error
        return { tasks: p.tasks, reason: "Model reassignment unavailable. Keeping the approved assignments." }
      })
      pool.signal.throwIfAborted()
      const reason =
        (phase === "initial" ? "Strategy" : phase === "repair" ? "Correction" : "Wave " + wave) +
        " · " +
        response.reason
      await save({
        ...current,
        phase: undefined,
        plan: update({
          tasks: response.tasks,
          decisions: [...(p.decisions ?? []), reason],
          state: phase === "adapt" ? "running" : "draft",
          verification: undefined,
          summary:
            phase === "adapt"
              ? "Preparing the next wave…"
              : phase === "repair"
                ? "Review the proposed corrective wave before dispatch."
                : "Review the model's assignments and checks before starting.",
        }),
      })
      return
    }
    const tasks = p.tasks.filter((t) => t.wave === wave)
    if (!tasks.length) {
      const changes = await git.difference(p.directory, p.base, p.head!)
      const checking = update({ state: "verifying", changes, summary: "Verifying the combined revision…" })
      await save({ ...current, plan: checking })
      const verification = await git.verify(checking, dir).then(
        (message) => ({ state: "review" as const, verification: message, summary: "Ready for Agent Review." }),
        (error) => ({
          state: "failed" as const,
          verification: failure(error),
          summary: "Verification failed. The target is unchanged.",
        }),
      )
      await save({ ...current, plan: { ...checking, ...verification, revision: checking.revision + 1 } })
      return
    }
    const slots = async () => {
      const workers = await pool.registry()
      const tree = await git.tree(p.directory, parent)
      return tasks.map((task) => {
        const registered = registry.workers.find((w) => w.id === task.worker)!
        const live = workers.workers.find((w) => w.id === task.worker)
        if (!live || !isDeepStrictEqual(registered, live))
          throw new Error("Worker registration changed. Start a new plan.")
        const params = { plan: id, task: task.id, directory: registered.directories[0]!, base: p.base, tree }
        const workspace = (operation: Worker.PlanWorkspace["operation"], patch?: string) =>
          transfer(pool, registered, { ...params, operation, patch })
        return { task, registered, workspace }
      })
    }
    const batchID = id + "-wave-" + wave
    if (!tasks[0]!.batch) {
      // A restart after admission can find a populated worker checkout. Never
      // prepare it again or create a second session for the same assignment.
      if (!(await pool.accepted(batchID))) {
        const patch = await git.difference(p.directory, p.base, parent)
        const prepared = await Promise.all(
          (await slots()).map(async (slot) => {
            const result = await slot.workspace("prepare", patch)
            return { ...slot.registered, directories: [result.directory] }
          }),
        )
        const manifest = {
          tasks: tasks.map((t) => ({
            id: t.id,
            worker: t.worker,
            prompt: assignment(p, t),
            resources: { cpu: 1, memoryBytes: 128 * 1024 * 1024 },
          })),
        }
        await pool.submit(batchID, { workers: prepared }, manifest)
      }
      await save({
        ...current,
        plan: update({
          summary: "Wave " + wave + " · Dispatched " + tasks.length + " tasks.",
          tasks: p.tasks.map((t) => (t.wave === wave ? { ...t, batch: batchID, state: "queued" } : t)),
        }),
      })
      return
    }
    const batch = await pool.batch(batchID)
    const status = batch.report?.tasks
    if (!status) return
    const progress = p.tasks.map((t) => {
      if (t.wave !== wave) return t
      const entry = status.find((e) => e.id === t.id)
      if (!entry || (entry.worker && entry.worker !== t.worker)) throw new Error("Batch assignment changed.")
      const detail = entry.detail ?? entry.queueReason ?? entry.recoveryReason
      const result = entry.text?.slice(0, 4000)
      if (t.state === entry.state && t.sessionID === entry.sessionID && t.detail === detail && t.result === result)
        return t
      return { ...t, state: entry.state, sessionID: entry.sessionID, detail, result }
    })
    if (!status.every((e) => done(e.state))) {
      if (progress.some((t, i) => t !== p.tasks[i])) await save({ ...current, plan: update({ tasks: progress }) })
      return
    }
    if (status.some((e) => e.state !== "succeeded" || !e.leaseReleased)) {
      await save({
        ...current,
        plan: update({
          tasks: progress,
          state: "failed",
          summary: "A task failed or its checkout is still reserved. Review the batch. No changes were applied.",
        }),
      })
      return
    }
    const assigned = await slots()
    const artifacts = await Promise.all(
      assigned.map(async (slot) => {
        const file = path.join(dir, slot.task.id + ".json")
        const schema = Schema.Struct({ id: Worker.Name, patch: Schema.String })
        if (await Bun.file(file).exists()) return Schema.decodeUnknownSync(schema)(await Bun.file(file).json())
        const result = await slot.workspace("collect")
        if (
          result.patch === undefined ||
          !status.some((e) => e.id === slot.task.id && e.directory === result.directory)
        )
          throw new Error("The task checkout does not match the recorded assignment.")
        const artifact = { id: slot.task.id, patch: result.patch }
        await pool.write(file, artifact)
        return artifact
      }),
    )
    const result = await git.integrate(p.directory, dir, parent, artifacts, current.strategy)
    if (result.conflicts.length) {
      await save({
        ...current,
        plan: update({
          state: "conflict",
          tasks: progress,
          summary: "Choose how to resolve overlapping hunks, then review the result.",
          conflicts: result.conflicts,
          changes: result.preview,
        }),
      })
      return
    }
    const next = update({ head: result.head, tasks: progress, summary: "Integrated wave " + wave + " in isolation." })
    const adapt = p.planner && p.planner !== "rules" && progress.some((t) => t.wave === wave + 1)
    await save({
      plan: adapt ? { ...next, state: "planning", summary: "Reviewing worker reports for the next wave…" } : next,
      phase: adapt ? "adapt" : undefined,
      registry,
      wave: wave + 1,
      parent: result.head,
    })
    await Promise.all(assigned.map((slot) => slot.workspace("discard").catch(() => undefined)))
  }

  const tick = async (queue?: "planning" | "running") => {
    if (!initialized) {
      for (const item of await list()) {
        if (item.state === "running") active.add(item.id)
        if (item.state === "planning") planning.add(item.id)
      }
      initialized = true
    }
    const ids = queue === "planning" ? [...planning] : queue === "running" ? [...active] : [...planning, ...active]
    for (const id of ids) {
      if (pool.signal.aborted || busy.has(id)) continue
      await locked(id, async () => {
        const current = await read(id)
        if (current.plan.state !== "running" && current.plan.state !== "planning") return
        if (queue && current.plan.state !== queue) return
        await execute(current).catch(async (error) => {
          if (pool.signal.aborted) return
          const last = await read(id)
          await save({
            ...last,
            plan: { ...last.plan, revision: last.plan.revision + 1, state: "failed", summary: failure(error) },
          })
        })
      })
    }
  }
  return { create, advance, tick, list, review: async (id: string) => (await read(id)).plan }
}
