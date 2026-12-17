export * as Workers from "./workers"

import { Credential } from "@opencode/core/credential"
import { Generate } from "@opencode/core/generate"
import { LocationServiceMap } from "@opencode/core/location-service-map"
import { Location } from "@opencode/core/location"
import { Plugin } from "@opencode/core/plugin"
import { AbsolutePath } from "@opencode/schema/schema"
import { Model } from "@opencode/schema/model"
import { Integration } from "@opencode/schema/integration"
import { Worker } from "@opencode/schema/worker"
import { Global } from "@opencode/util/global"
import { Flock } from "@opencode/util/flock"
import { makeGlobalNode } from "@opencode/util/effect/app-node"
import { Context, Effect, Layer, Schema } from "effect"
import { mkdir, readdir, rename, rm } from "node:fs/promises"
import { randomBytes, randomUUID, timingSafeEqual } from "node:crypto"
import path from "node:path"
import type { OpenCodeClient } from "@opencode/client/promise"
import { realpath } from "node:fs/promises"
import { WorkerPool } from "./worker-pool"
import { createPlans } from "./worker-plans"
import { workspace } from "./worker-plan-git"
import { createWorkerTunnelHub, type WorkerTunnelHub } from "./worker-tunnel"
import { InfrastructureAccess } from "./infrastructure-access"
import { ServerAccess } from "@opencode/protocol/server-access"
import { UnauthorizedError } from "@opencode/protocol/errors"
import { ConsoleForbiddenError } from "@opencode/protocol/console"
import { optional } from "@opencode/schema/schema"
import { HostResources } from "@opencode/schema/host-resources"
import { Memory } from "@opencode/schema/memory"

export interface Interface {
  readonly plan: (input: Worker.PlanInput, scope?: ServerAccess.Principal) => Promise<Worker.Plan>
  readonly plans: (scope?: ServerAccess.Principal) => Promise<readonly Worker.Plan[]>
  readonly reviewPlan: (id: string, scope?: ServerAccess.Principal) => Promise<Worker.Plan>
  readonly advancePlan: (id: string, action: Worker.PlanAction, scope?: ServerAccess.Principal) => Promise<Worker.Plan>
  readonly planWorkspace: (input: Worker.PlanWorkspace, scope?: ServerAccess.Principal) => Promise<Worker.PlanCheckout>
  readonly invite: (input: Worker.InvitationRequest, scope?: ServerAccess.Principal) => Promise<Worker.Invitation>
  readonly revokeInvitation: (code: string, scope?: ServerAccess.Principal) => Promise<void>
  readonly enroll: (input: Worker.Enrollment) => Promise<Worker.Status>
  readonly enrollTunnel: (input: {
    code: string
    directories: readonly string[]
  }) => Promise<{ worker: typeof Worker.TunnelRegistration.Type; token: string }>
  readonly authenticateTunnel: (workerID: string, token: string) => Promise<typeof Worker.TunnelRegistration.Type>
  readonly tunnel: WorkerTunnelHub
  readonly list: (scope?: ServerAccess.Principal) => Promise<Worker.Snapshot>
  readonly add: (
    input: Worker.Register | typeof Worker.LocalRegistration.Type,
    scope?: ServerAccess.Principal,
  ) => Promise<Worker.Status>
  readonly remove: (id: string, scope?: ServerAccess.Principal) => Promise<void>
  readonly probe: (id: string, scope?: ServerAccess.Principal) => Promise<Worker.Status>
  readonly submit: (manifest: Worker.Manifest, scope?: ServerAccess.Principal) => Promise<Worker.Batch>
  readonly recover: (id: string, task: string, scope?: ServerAccess.Principal) => Promise<Worker.Batch>
  readonly collect: (id: string, task: string, scope?: ServerAccess.Principal) => Promise<Worker.Artifact>
  readonly attention: (id: string, scope?: ServerAccess.Principal) => Promise<Worker.Inbox>
  readonly answer: (id: string, answer: Worker.Answer, scope?: ServerAccess.Principal) => Promise<void>
  readonly resources: (id: string, scope?: ServerAccess.Principal) => Promise<HostResources.Snapshot>
  readonly memory: (id: string, scope?: ServerAccess.Principal) => Promise<Memory.Snapshot>
  readonly memoryCaptures: (id: string, scope?: ServerAccess.Principal) => Promise<ReadonlyArray<Memory.Capture>>
  readonly startMemoryCapture: (
    id: string,
    input: Memory.CaptureStart,
    scope?: ServerAccess.Principal,
  ) => Promise<Memory.Capture>
  readonly cancelMemoryCapture: (
    id: string,
    captureID: Memory.CaptureID,
    scope?: ServerAccess.Principal,
  ) => Promise<Memory.Capture>
  readonly deleteMemoryCapture: (
    id: string,
    captureID: Memory.CaptureID,
    scope?: ServerAccess.Principal,
  ) => Promise<void>
  readonly downloadMemoryCapture: (
    id: string,
    captureID: Memory.CaptureID,
    scope?: ServerAccess.Principal,
  ) => Promise<Uint8Array>
  readonly control: (id: string, control: Worker.Control, scope?: ServerAccess.Principal) => Promise<void>
}
export class Service extends Context.Service<Service, Interface>()("@opencode/Workers") {}

const Metadata = Schema.Struct({
  id: Worker.Name,
  createdAt: Schema.String,
  manifest: Worker.Manifest,
  accountID: optional(Schema.String),
  workspaceID: optional(Schema.String),
  ownerID: optional(Schema.String),
  credentialID: optional(Schema.String),
})
const terminal = (report?: Worker.Report) =>
  Boolean(report?.tasks.every((task) => ["succeeded", "failed", "interrupted"].includes(task.state)))
const directoryKey = (directory: string) =>
  /^[a-zA-Z]:[\\/]/.test(directory)
    ? path.win32
        .normalize(directory)
        .toLowerCase()
        .replace(/[\\/]$/, "")
    : path.posix.normalize(directory).replace(/\/$/, "") || "/"

export type LocalConnection = { readonly ready: () => boolean; readonly client: () => OpenCodeClient }

function layer(directory?: string, accessOptions?: InfrastructureAccess.Options, local?: LocalConnection) {
  return Layer.effect(
    Service,
    Effect.gen(function* () {
      const global = yield* Global.Service
      const credential = yield* Credential.Service
      const locations = yield* LocationServiceMap.Service
      const infrastructure = yield* Effect.provide(
        InfrastructureAccess.Service,
        InfrastructureAccess.layer(accessOptions),
      )
      const verify = async (token: string, resourceID: string, workspaceID?: string) => {
        const result = await Effect.runPromise(
          infrastructure.verify(token, resourceID, workspaceID).pipe(Effect.result),
        )
        if (result._tag === "Failure") throw result.failure
        return result.success
      }
      const denied = () => new ConsoleForbiddenError({ message: "Infrastructure access denied" })
      const manage = (scope?: ServerAccess.Principal) => {
        if (scope && scope.access.ownerRole !== "admin") throw denied()
      }
      const root = path.resolve(directory ?? path.join(global.state, "workers"))
      const config = path.join(root, "workers.json")
      const batches = path.join(root, "batches")
      const abort = new AbortController()
      const state = {
        busy: false,
        active: undefined as Promise<void> | undefined,
        error: undefined as string | undefined,
      }
      const coordinator = randomUUID()
      const tunnelHub = createWorkerTunnelHub()
      const tunnelFetch = (workerID: string) => tunnelHub.fetch(workerID)
      const connections = new Map<string, Worker.Status>()
      const failures = new Map<string, string>()
      const name = (id: string) => Schema.decodeUnknownSync(Worker.Name)(id)
      const folder = (id: string) => path.join(batches, name(id))
      const io = <A>(run: () => Promise<A>) =>
        Effect.tryPromise({ try: run, catch: (error) => new Error(String(error)) })
      const run = <A>(effect: Effect.Effect<A>) => Effect.runPromise(effect)
      const environment = async (file = config) => {
        const registry = await WorkerPool.readConfig(file)
        const secrets = await Promise.all(
          registry.workers
            .filter((worker) => worker.kind !== "local" && worker.kind !== "tunnel")
            .map(async (worker) => {
              const stored = await run(credential.get(Credential.ID.make(worker.passwordEnv)))
              return [
                worker.passwordEnv,
                stored?.integrationID === `redcode-worker:${worker.id}` && stored.value.type === "key"
                  ? stored.value.key
                  : undefined,
              ] as const
            }),
        )
        return Object.fromEntries(secrets)
      }
      const batch = async (id: string): Promise<Worker.Batch> => {
        const metadata = Schema.decodeUnknownSync(Metadata)(await Bun.file(path.join(folder(id), "batch.json")).json())
        const reportFile = Bun.file(path.join(folder(id), "report.json"))
        const report = (await reportFile.exists())
          ? Schema.decodeUnknownSync(Worker.Report)(await reportFile.json())
          : undefined
        return {
          id: metadata.id,
          createdAt: metadata.createdAt,
          manifest: metadata.manifest,
          ...(metadata.accountID ? { accountID: metadata.accountID } : {}),
          ...(metadata.workspaceID ? { workspaceID: metadata.workspaceID } : {}),
          ...(report ? { report } : {}),
          observing: state.busy && !terminal(report),
          ...(failures.has(id) ? { error: failures.get(id) } : {}),
        }
      }
      const all = async () => {
        const entries = await readdir(batches, { withFileTypes: true })
        const committed = await Promise.all(
          entries
            .filter((entry) => entry.isDirectory() && Schema.is(Worker.Name)(entry.name))
            .map(async (entry) =>
              (await Bun.file(path.join(folder(entry.name), "batch.json")).exists()) ? entry.name : undefined,
            ),
        )
        return Promise.all(committed.filter((id) => id !== undefined).map((id) => batch(id)))
      }
      const ready = () => {
        if (state.error) throw new Error(state.error)
        abort.signal.throwIfAborted()
      }
      const input = async (id: string) => ({
        coordinator,
        local: local?.client,
        tunnel: tunnelFetch,
        config: path.join(folder(id), "registry.json"),
        manifest: path.join(folder(id), "manifest.json"),
        report: path.join(folder(id), "report.json"),
        environment: await environment(path.join(folder(id), "registry.json")),
        signal: abort.signal,
        authorize: async (worker: Worker.Registration, directory: string) => {
          const metadata = Schema.decodeUnknownSync(Metadata)(
            await Bun.file(path.join(folder(id), "batch.json")).json(),
          )
          if (!metadata.credentialID) return
          const saved = await run(credential.get(Credential.ID.make(metadata.credentialID)))
          if (!saved || saved.value.type !== "key" || !worker.resourceID) throw denied()
          const access = await verify(saved.value.key, worker.resourceID, metadata.workspaceID)
          if (
            access.accountID !== metadata.accountID ||
            (!metadata.workspaceID && access.ownerID !== metadata.ownerID) ||
            (!access.ownerRole && !access.directories.includes(directoryKey(directory)))
          )
            throw denied()
        },
      })
      const permitted = async (worker: Worker.Registration, scope?: ServerAccess.Principal) => {
        if (!scope) return worker
        if (!worker.resourceID) return undefined
        const access = await verify(scope.token, worker.resourceID, scope.access.workspaceID).catch(() => undefined)
        if (!access || (!scope.access.workspaceID && access.ownerID !== scope.access.ownerID)) return undefined
        const directories = access.ownerRole
          ? worker.directories
          : worker.directories.filter((directory) => access.directories.includes(directoryKey(directory)))
        return directories.length ? { ...worker, directories } : undefined
      }
      const visible = (item: Worker.Batch, scope?: ServerAccess.Principal) =>
        !scope ||
        scope.access.ownerRole === "admin" ||
        (item.accountID === scope.access.accountID && item.workspaceID === scope.access.workspaceID) ||
        (!!scope.access.workspaceID &&
          item.workspaceID === scope.access.workspaceID &&
          ["owner", "admin"].includes(scope.access.organizationRole ?? ""))
      const authorizedBatch = async (id: string, scope?: ServerAccess.Principal) => {
        const item = await batch(id)
        if (!visible(item, scope)) throw denied()
        if (scope) {
          const registry = await WorkerPool.readConfig(path.join(folder(id), "registry.json"))
          if (
            !(
              await Promise.all(
                registry.workers
                  .filter((worker) => worker.kind !== "local" && worker.kind !== "tunnel")
                  .map(async (worker) => {
                    const allowed = await permitted(worker, scope)
                    return !!allowed && allowed.directories.length === worker.directories.length
                  }),
              )
            ).every(Boolean)
          )
            throw denied()
        }
        return item
      }
      const crossBatchState = async (excludeBatchID: string) => {
        const busySlots = new Set<string>()
        const reservedByOrigin = new Map<string, { cpu: number; memoryBytes: number }>()
        const others = (await all()).filter((item) => item.id !== excludeBatchID && !terminal(item.report))
        for (const item of others) {
          if (!item.report) continue
          const registry = await WorkerPool.readConfig(path.join(folder(item.id), "registry.json")).catch(
            () => undefined,
          )
          for (const entry of item.report.tasks) {
            if (entry.state === "queued" || ["succeeded", "failed", "interrupted"].includes(entry.state)) continue
            const worker = registry?.workers.find((candidate) => candidate.id === entry.worker)
            if (worker && entry.directory) busySlots.add(WorkerPool.slotKey(worker, entry.directory))
            if (entry.url) {
              const resources = item.manifest.tasks.find((task) => task.id === entry.id)?.resources
              if (resources) {
                const current = reservedByOrigin.get(entry.url) ?? { cpu: 0, memoryBytes: 0 }
                reservedByOrigin.set(entry.url, {
                  cpu: current.cpu + resources.cpu,
                  memoryBytes: current.memoryBytes + resources.memoryBytes,
                })
              }
            }
          }
        }
        return {
          busySlots,
          externalReserved: (worker: Worker.Registration) =>
            reservedByOrigin.get(WorkerPool.placement(worker)) ?? { cpu: 0, memoryBytes: 0 },
        }
      }
      const pump = async () => {
        if (state.error || state.busy || abort.signal.aborted || (local && !local.ready())) return
        state.busy = true
        const current = (async () => {
          const pending = (await all())
            .filter((item) => !terminal(item.report))
            .sort((a, b) => a.createdAt.localeCompare(b.createdAt))
          for (const item of pending) {
            const cross = await crossBatchState(item.id)
            await WorkerPool.run({
              ...(await input(item.id)),
              busySlots: cross.busySlots,
              externalReserved: cross.externalReserved,
              timeoutMs: 500,
              pollMs: 100,
            }).then(
              () => failures.delete(item.id),
              () => failures.set(item.id, "Could not observe this batch. Check worker connections and credentials."),
            )
            if (!terminal((await batch(item.id)).report)) continue
            const metadata = Schema.decodeUnknownSync(Metadata)(
              await Bun.file(path.join(folder(item.id), "batch.json")).json(),
            )
            if (metadata.credentialID) await run(credential.remove(Credential.ID.make(metadata.credentialID)))
          }
        })()
        state.active = current
        try {
          await current
        } finally {
          if (state.active === current) state.active = undefined
          state.busy = false
        }
      }
      if (typeof Bun === "undefined") state.error = "Worker coordination requires a Bun host"
      if (!state.error) {
        yield* io(() => mkdir(batches, { recursive: true, mode: 0o700 }))
        const lease = yield* io(() => Flock.acquire(root, { dir: path.join(root, "owner"), timeoutMs: 100 })).pipe(
          Effect.option,
        )
        if (lease._tag === "None") state.error = "Another server owns this worker coordinator"
        if (lease._tag === "Some") yield* Effect.addFinalizer(() => io(() => lease.value.release()).pipe(Effect.ignore))
        yield* io(pump).pipe(
          Effect.uninterruptible,
          Effect.catch(() => Effect.void),
          Effect.delay("1 second"),
          Effect.forever,
          Effect.forkScoped,
        )
        // Connection health is an advisory read model; it never releases checkout reservations or redispatches work.
        yield* io(async () => {
          if (state.error || abort.signal.aborted) return
          const registry = await WorkerPool.readConfig(config)
          const secrets = await environment()
          await Promise.all(
            registry.workers.map(async (worker) => {
              const health = await WorkerPool.health(worker, secrets, local?.client, tunnelFetch).catch(() => undefined)
              connections.set(worker.id, {
                worker,
                connection: health ? "online" : "offline",
                ...(health
                  ? {
                      platform: health.platform,
                      latencyMs: health.latencyMs,
                      ...(health.capabilities ? { capabilities: health.capabilities } : {}),
                    }
                  : {}),
              })
            }),
          )
        }).pipe(
          Effect.catch(() => Effect.void),
          Effect.delay("10 seconds"),
          Effect.forever,
          Effect.forkScoped,
        )
        // Abort dispatch before joining the pump, then release ownership after its journal writes finish.
        yield* Effect.addFinalizer(() =>
          Effect.sync(() => {
            abort.abort()
            tunnelHub.closeAll()
          }),
        )
      }
      const mutate = <A>(operation: () => Promise<A>) => {
        ready()
        return Flock.withLock("workers-api", operation, {
          dir: path.join(root, "mutations"),
          signal: abort.signal,
          timeoutMs: 2_000,
        })
      }
      const invitations = new Map<string, Worker.Invitation>()
      // Called only under the registry mutation lock, including enrollment's create-only check.
      const register = async (
        value: Worker.Register | typeof Worker.LocalRegistration.Type,
        scope?: ServerAccess.Principal,
        createOnly = false,
      ) => {
        if (createOnly && (await WorkerPool.readConfig(config)).workers.some((worker) => worker.id === value.id))
          throw new Error("This worker ID is already registered")
        manage(scope)
        const resourceID = "kind" in value ? infrastructure.resourceID : value.resourceID
        if (scope) {
          if (!resourceID) throw denied()
          const access = await verify(scope.token, resourceID)
          if (access.ownerRole !== "admin" || access.ownerID !== scope.access.ownerID) throw denied()
        }
        if ("kind" in value) {
          if (!local?.ready()) throw new Error("Local batches require a ready server listener")
          const worker = {
            ...value,
            resourceID: infrastructure.resourceID,
            directories: await Promise.all(value.directories.map((directory) => realpath(directory))),
          }
          const health = await WorkerPool.health(worker, {}, local.client)
          await WorkerPool.add(config, worker)
          const status: Worker.Status = {
            worker,
            connection: "online",
            platform: health.platform,
            latencyMs: health.latencyMs,
            ...(health.capabilities ? { capabilities: health.capabilities } : {}),
          }
          connections.set(worker.id, status)
          return status
        }
        if (
          value.resourceID &&
          (await WorkerPool.readConfig(config)).workers.some(
            (item) =>
              item.kind !== "local" &&
              item.kind !== "tunnel" &&
              item.resourceID === value.resourceID &&
              item.environmentID !== value.environmentID &&
              (item.environmentID || value.environmentID),
          )
        )
          throw new Error(
            "An isolated environment needs its own Console resource; do not share grants across environments",
          )
        const stored = await run(
          credential.create({
            integrationID: Integration.ID.make(`redcode-worker:${value.id}`),
            value: { type: "key", key: value.password },
            activate: false,
          }),
        )
        const worker = {
          id: value.id,
          url: value.url,
          directories: value.directories,
          ...(value.resourceID ? { resourceID: value.resourceID } : {}),
          ...(value.environmentID ? { environmentID: value.environmentID } : {}),
          ...(value.environmentProxy !== undefined ? { environmentProxy: value.environmentProxy } : {}),
          tags: value.tags,
          passwordEnv: stored.id,
        }
        const health = await WorkerPool.health(worker, { [stored.id]: value.password }).catch(async () => {
          await run(credential.remove(stored.id))
          throw new Error("Could not authenticate this worker. Check its address and password.")
        })
        await WorkerPool.add(config, worker).catch(async (error: unknown) => {
          await run(credential.remove(stored.id))
          throw error
        })
        const status: Worker.Status = {
          worker,
          connection: "online",
          platform: health.platform,
          latencyMs: health.latencyMs,
          ...(health.capabilities ? { capabilities: health.capabilities } : {}),
        }
        connections.set(worker.id, status)
        return status
      }
      const trusted = (scope?: ServerAccess.Principal) => {
        ready()
        if (scope) throw denied()
      }
      const planner = createPlans(root, {
        status: (id) => connections.get(id)?.connection,
        generate: async (directory, selection, prompt, signal) => {
          const request = Effect.gen(function* () {
            yield* Plugin.awaitActivation
            const generator = yield* Generate.Service
            return yield* generator.text({
              prompt,
              model: selection === "default" ? undefined : Model.Ref.parse(selection),
            })
          }).pipe(Effect.provide(locations.get(Location.Ref.make({ directory: AbsolutePath.make(directory) }))))
          return Effect.runPromise(request, { signal }).catch(() => {
            throw new Error("Planning failed. Choose a connected text model on the coordinator and try again.")
          })
        },
        registry: () => WorkerPool.readConfig(config),
        workspace: async (worker, request, signal) => {
          const client = WorkerPool.client(worker, await environment(), local?.client, tunnelFetch)
          return client.workers.planWorkspace(request, { signal })
        },
        accepted: (id) => Bun.file(path.join(folder(id), "batch.json")).exists(),
        batch,
        write,
        signal: abort.signal,
        submit: (id, registry, manifest) =>
          mutate(async () => {
            // The deterministic wave ID and last-written batch file are the admission receipt.
            if (await Bun.file(path.join(folder(id), "batch.json")).exists()) return
            await mkdir(folder(id), { recursive: true, mode: 0o700 })
            await write(path.join(folder(id), "registry.json"), registry)
            await write(path.join(folder(id), "manifest.json"), manifest)
            await write(path.join(folder(id), "batch.json"), { id, createdAt: new Date().toISOString(), manifest })
          }),
      })
      if (!state.error)
        for (const queue of ["running", "planning"] as const)
          yield* io(() => planner.tick(queue)).pipe(
            Effect.uninterruptible,
            Effect.catch(() => Effect.void),
            Effect.delay("1 second"),
            Effect.forever,
            Effect.forkScoped,
          )
      return Service.of({
        plan: (input, scope) => {
          trusted(scope)
          return planner.create(input)
        },
        plans: (scope) => {
          trusted(scope)
          return planner.list()
        },
        reviewPlan: (id, scope) => {
          trusted(scope)
          return planner.review(id)
        },
        advancePlan: (id, action, scope) => {
          trusted(scope)
          return planner.advance(id, action)
        },
        planWorkspace: (input, scope) => {
          trusted(scope)
          return Flock.withLock(`${input.plan}/${input.task}`, () => workspace(root, input), {
            dir: path.join(root, "checkout-locks"),
            signal: abort.signal,
            timeoutMs: 45_000,
          })
        },
        control: async (id, control, scope) => {
          ready()
          await authorizedBatch(id, scope)
          await WorkerPool.control(await input(id), control)
        },
        attention: async (id, scope) => {
          ready()
          const current = await authorizedBatch(id, scope)
          if (!current.report || terminal(current.report)) return { data: [], unavailable: [] }
          return WorkerPool.attention(await input(id))
        },
        answer: async (id, answer, scope) => {
          ready()
          await authorizedBatch(id, scope)
          await WorkerPool.answer(await input(id), answer)
        },
        resources: async (id, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope))) throw denied()
          return WorkerPool.resources(worker, await environment(), local?.client, tunnelFetch)
        },
        memory: async (id, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope)) || (scope && scope.access.ownerRole !== "admin"))
            throw denied()
          return WorkerPool.memory(worker, await environment(), local?.client, tunnelFetch)
        },
        memoryCaptures: async (id, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope)) || (scope && scope.access.ownerRole !== "admin"))
            throw denied()
          return WorkerPool.memoryCaptures(worker, await environment(), local?.client, tunnelFetch)
        },
        startMemoryCapture: async (id, capture, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope)) || (scope && scope.access.ownerRole !== "admin"))
            throw denied()
          return WorkerPool.startMemoryCapture(worker, await environment(), capture, local?.client, tunnelFetch)
        },
        cancelMemoryCapture: async (id, captureID, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope)) || (scope && scope.access.ownerRole !== "admin"))
            throw denied()
          return WorkerPool.cancelMemoryCapture(worker, await environment(), captureID, local?.client, tunnelFetch)
        },
        deleteMemoryCapture: async (id, captureID, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope)) || (scope && scope.access.ownerRole !== "admin"))
            throw denied()
          return WorkerPool.deleteMemoryCapture(worker, await environment(), captureID, local?.client, tunnelFetch)
        },
        downloadMemoryCapture: async (id, captureID, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((worker) => worker.id === id)
          if (!worker || !(await permitted(worker, scope)) || (scope && scope.access.ownerRole !== "admin"))
            throw denied()
          return WorkerPool.downloadMemoryCapture(worker, await environment(), captureID, local?.client, tunnelFetch)
        },
        list: async (scope) => {
          if (state.error) return { available: false, reason: state.error, workers: [], batches: [] }
          const registry = await WorkerPool.readConfig(config)
          const workers = (await Promise.all(registry.workers.map((worker) => permitted(worker, scope)))).filter(
            (worker) => worker !== undefined,
          )
          return {
            available: true,
            localExecution: {
              available: !!local?.ready(),
              ...(!local?.ready() ? { reason: "Local batches require a ready server listener" } : {}),
            },
            workers: workers.map((worker) => ({
              ...(connections.get(worker.id) ?? { connection: "unchecked" as const }),
              worker,
            })),
            batches: (
              await Promise.all(
                (await all())
                  .filter((item) => visible(item, scope))
                  .map(async (item) => await authorizedBatch(item.id, scope).catch(() => undefined)),
              )
            )
              .filter((item) => item !== undefined)
              .sort((a, b) => b.createdAt.localeCompare(a.createdAt)),
          }
        },
        add: (value, scope) => mutate(() => register(value, scope)),
        invite: (value, scope) =>
          mutate(async () => {
            manage(scope)
            if ((await WorkerPool.readConfig(config)).workers.some((worker) => worker.id === value.id))
              throw new Error("This worker ID is already registered")
            invitations.forEach((invitation, code) => {
              if (invitation.expiresAt <= Date.now() || invitation.id === value.id) invitations.delete(code)
            })
            if (invitations.size >= 1_000) throw new Error("Too many active worker invitations")
            const invitation = {
              ...value,
              code: randomBytes(32).toString("base64url"),
              expiresAt: Date.now() + 10 * 60_000,
            }
            invitations.set(invitation.code, invitation)
            return invitation
          }),
        revokeInvitation: (code, scope) =>
          mutate(async () => {
            manage(scope)
            invitations.delete(code)
          }),
        enroll: (value) =>
          mutate(async () => {
            const invitation = invitations.get(value.code)
            if (!invitation || invitation.expiresAt <= Date.now()) {
              invitations.delete(value.code)
              throw new UnauthorizedError({ message: "Worker invitation expired, revoked or already used" })
            }
            const result = await register(
              {
                id: invitation.id,
                tags: invitation.tags,
                url: value.url,
                password: value.password,
                directories: value.directories,
              },
              undefined,
              true,
            )
            invitations.delete(value.code)
            return result
          }),
        tunnel: tunnelHub,
        enrollTunnel: (value) =>
          mutate(async () => {
            const invitation = invitations.get(value.code)
            if (!invitation || invitation.expiresAt <= Date.now()) {
              invitations.delete(value.code)
              throw new UnauthorizedError({ message: "Worker invitation expired, revoked or already used" })
            }
            if ((await WorkerPool.readConfig(config)).workers.some((worker) => worker.id === invitation.id))
              throw new Error("This worker ID is already registered")
            const directories = Schema.decodeUnknownSync(Worker.TunnelRegistration.fields.directories)(
              value.directories,
            )
            const token = randomBytes(32).toString("base64url")
            const stored = await run(
              credential.create({
                integrationID: Integration.ID.make(`redcode-worker-tunnel:${invitation.id}`),
                value: { type: "key", key: token },
                activate: false,
              }),
            )
            const worker: typeof Worker.TunnelRegistration.Type = {
              id: invitation.id,
              kind: "tunnel",
              directories,
              tags: invitation.tags,
              tokenEnv: stored.id,
            }
            await WorkerPool.add(config, worker).catch(async (error: unknown) => {
              await run(credential.remove(stored.id))
              throw error
            })
            invitations.delete(value.code)
            connections.set(worker.id, { worker, connection: "online" })
            return { worker, token }
          }),
        authenticateTunnel: async (id, token) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((entry) => entry.id === id)
          if (!worker || worker.kind !== "tunnel")
            throw new UnauthorizedError({ message: "Tunnel worker is not registered" })
          const stored = await run(credential.get(Credential.ID.make(worker.tokenEnv)))
          if (!stored || stored.integrationID !== `redcode-worker-tunnel:${worker.id}` || stored.value.type !== "key")
            throw new UnauthorizedError({ message: "Tunnel worker credential is invalid" })
          const actual = Buffer.from(token)
          const expected = Buffer.from(stored.value.key)
          if (actual.length !== expected.length || !timingSafeEqual(actual, expected))
            throw new UnauthorizedError({ message: "Tunnel worker token is invalid" })
          connections.set(worker.id, { worker, connection: "online" })
          return worker
        },
        remove: (id, scope) =>
          mutate(async () => {
            manage(scope)
            const activeBatches = (await all()).filter((item) => !terminal(item.report))
            const busy = activeBatches.some(
              (item) =>
                item.report?.tasks.some(
                  (entry) => entry.worker === id && !["succeeded", "failed", "interrupted"].includes(entry.state),
                ) || item.manifest.tasks.some((task) => task.worker === id),
            )
            if (busy) throw new Error("Wait for active tasks assigned to this worker to finish before removing it")
            const worker = (await WorkerPool.readConfig(config)).workers.find((entry) => entry.id === id)
            await WorkerPool.remove(config, id)
            if (worker?.kind === "tunnel") {
              tunnelHub.disconnect(id)
              await run(credential.remove(Credential.ID.make(worker.tokenEnv)))
            } else if (worker && worker.kind !== "local") {
              await run(credential.remove(Credential.ID.make(worker.passwordEnv)))
            }
            connections.delete(id)
          }),
        probe: async (id, scope) => {
          ready()
          const worker = (await WorkerPool.readConfig(config)).workers.find((entry) => entry.id === id)
          if (!worker) throw new Error("Worker does not exist")
          const authorized = await permitted(worker, scope)
          if (!authorized) throw denied()
          const health = await WorkerPool.health(worker, await environment(), local?.client, tunnelFetch).catch(
            () => undefined,
          )
          const status: Worker.Status = {
            worker: authorized,
            connection: health ? "online" : "offline",
            ...(health
              ? {
                  platform: health.platform,
                  latencyMs: health.latencyMs,
                  ...(health.capabilities ? { capabilities: health.capabilities } : {}),
                }
              : {}),
          }
          connections.set(id, status)
          return status
        },
        submit: (manifest, scope) =>
          mutate(async () => {
            const original = await WorkerPool.readConfig(config)
            const registry = {
              workers: (await Promise.all(original.workers.map((worker) => permitted(worker, scope)))).filter(
                (worker) => worker !== undefined,
              ),
            }
            if (new Set(manifest.tasks.map((task) => task.id)).size !== manifest.tasks.length)
              throw new Error("Task IDs must be unique")
            const secrets = await environment()
            for (const task of manifest.tasks) {
              if (
                !registry.workers.some(
                  (worker) =>
                    (!task.worker || task.worker === worker.id) &&
                    (task.tags ?? []).every((tag) => worker.tags.includes(tag)) &&
                    (worker.kind === "local"
                      ? local?.ready()
                      : worker.kind === "tunnel"
                        ? true
                        : secrets[worker.passwordEnv]),
                )
              )
                throw new Error(`No authenticated eligible worker for task ${task.id}`)
            }
            const id = `batch-${randomUUID()}`
            const credentialID = scope ? Credential.ID.make(`redcode-batch:${id}`) : undefined
            if (scope && credentialID)
              await run(
                credential.create({
                  id: credentialID,
                  integrationID: Integration.ID.make("redcode-batch"),
                  value: { type: "key", key: scope.token },
                  activate: false,
                }),
              )
            await mkdir(folder(id), { mode: 0o700 })
            await write(path.join(folder(id), "registry.json"), registry)
            await write(path.join(folder(id), "manifest.json"), manifest)
            await write(path.join(folder(id), "batch.json"), {
              id,
              createdAt: new Date().toISOString(),
              manifest,
              ...(scope
                ? {
                    accountID: scope.access.accountID,
                    ownerID: scope.access.ownerID,
                    workspaceID: scope.access.workspaceID,
                    credentialID,
                  }
                : {}),
            })
            return batch(id)
          }),
        recover: (id, task, scope) =>
          mutate(async () => {
            await authorizedBatch(id, scope)
            if (state.active) await Promise.race([state.active.catch(() => undefined), Bun.sleep(2_000)])
            if (state.busy) throw new Error("The coordinator is observing this batch; try again shortly")
            state.busy = true
            try {
              const cross = await crossBatchState(id)
              await WorkerPool.run({
                ...(await input(id)),
                busySlots: cross.busySlots,
                externalReserved: cross.externalReserved,
                recoverTask: name(task),
                timeoutMs: 500,
                pollMs: 100,
              })
              failures.delete(id)
            } finally {
              state.busy = false
            }
            return batch(id)
          }),
        collect: async (id, task, scope) => {
          ready()
          await authorizedBatch(id, scope)
          const savedPath = path.join(folder(id), `artifact-${name(task)}.json`)
          const saved = Bun.file(savedPath)
          if (await saved.exists()) return Schema.decodeUnknownSync(Worker.Artifact)(await saved.json())
          const original = await batch(id)
          const output = path.join(folder(id), `collected-${randomUUID()}`)
          const registry = path.join(folder(id), "registry.json")
          const collected = await WorkerPool.collect({
            ...(await input(id)),
            config: registry,
            environment: await environment(registry),
            task: name(task),
            output,
          })
          const artifact = {
            task: original.report!.tasks.find((entry) => entry.id === task)!,
            files: collected.files,
            patch: await Bun.file(path.join(output, "changes.patch")).text(),
            patchSha256: collected.patchSha256,
            collectedAt: collected.collectedAt,
          }
          await write(savedPath, artifact)
          return artifact
        },
      })
    }),
  )
}

export const configured = (directory?: string, access?: InfrastructureAccess.Options, local?: LocalConnection) =>
  makeGlobalNode({
    service: Service,
    layer: layer(directory, access, local),
    deps: [Global.node, Credential.node, LocationServiceMap.node],
  })
export const node = configured()

async function write(file: string, value: unknown) {
  const temporary = `${file}.${randomUUID()}.tmp`
  await Bun.write(temporary, JSON.stringify(value, null, 2), { mode: 0o600 })
  await rename(temporary, file).catch(async (error: unknown) => {
    await rm(temporary, { force: true })
    throw error
  })
}
