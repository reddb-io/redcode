import { expect, setSystemTime } from "bun:test"
import { mkdir } from "node:fs/promises"
import path from "node:path"
import { OpenCode } from "@opencode/client/promise"
import { Session } from "@opencode/schema/session"
import { SessionMessage } from "@opencode/schema/session-message"
import { Context, Effect, Exit, Layer, RcMap, Schema, Scope } from "effect"
import { LocationServiceMap } from "@opencode/core/location-service-map"
import { Form } from "@opencode/core/form"
import { Permission } from "@opencode/core/permission"
import { Attention } from "@opencode/schema/attention"
import { HostResources } from "@opencode/schema/host-resources"
import { ServerCapabilities } from "@opencode/schema/server-capabilities"
import { HttpEffect, HttpRouter, HttpServer } from "effect/unstable/http"
import { llmClient } from "@opencode/core/effect/app-node-platform"
import { SessionRunnerModel } from "@opencode/core/session/runner/model"
import { LanguageModel, LLMClient } from "../../ai/src"
import { OpenAIChat } from "../../ai/src/protocols/openai-chat"
import { TestLLM } from "../../ai/src/testing"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { it } from "../../core/test/lib/effect"
import { WorkerPool } from "../../cli/src/workers/pool"
import { ServerProcess } from "../src/process"
import { createRoutes } from "../src/routes"

const startServer = Effect.fnUntraced(function* (directory: string, content = "{}") {
  const server = yield* ServerProcess.start<never, never>({
    hostname: "127.0.0.1",
    port: 0,
    password: "secret",
    app: { version: "test" },
    workers: { directory: `${directory}/coordinator` },
    database: { path: ":memory:" },
    config: { directory, global: false, project: false, content },
    models: { fetch: false },
    fs: { filewatcher: false, fff: false },
  })
  return {
    base: HttpServer.formatAddress(server.address),
    headers: { authorization: `Basic ${btoa("opencode:secret")}` },
  }
})

it.live(
  "previews the first model plan in a cold checkout with default and explicit model selection",
  () =>
    Effect.gen(function* () {
      const root = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const calls: string[] = []
      const model = Bun.serve({
        hostname: "127.0.0.1",
        port: 0,
        async fetch(request) {
          const payload = await request.json()
          calls.push(payload.model)
          const content = JSON.stringify({
            strategy: "Split implementation and tests.",
            tasks: [
              { wave: 1, worker: "alpha", specialty: "Implementation", instruction: "Write the module." },
              { wave: 1, worker: "beta", specialty: "Tests", instruction: "Write independent tests." },
            ],
          })
          const event = {
            id: "first-preview",
            object: "chat.completion.chunk",
            created: 1,
            model: payload.model,
            choices: [{ index: 0, delta: { role: "assistant", content }, finish_reason: "stop" }],
          }
          return new Response(`data: ${JSON.stringify(event)}\n\ndata: [DONE]\n\n`, {
            headers: { "Content-Type": "text/event-stream" },
          })
        },
      })
      yield* Effect.addFinalizer(() => Effect.promise(() => model.stop(true)))
      const limit = { context: 128000, output: 8192 }
      const host = yield* startServer(
        root.path,
        JSON.stringify({
          model: "lab/primary",
          providers: {
            lab: {
              package: "@opencode/ai/providers/openai-compatible",
              settings: { baseURL: new URL("/v1", model.url).href, apiKey: "fixture" },
              models: { primary: { limit }, planner: { limit } },
            },
          },
        }),
      )
      const api = OpenCode.make({ baseUrl: host.base, headers: host.headers })
      yield* Effect.promise(async () => {
        const workers = ["alpha", "beta"]
        for (const id of workers) {
          const directory = path.join(root.path, id)
          await mkdir(directory)
          await api.workers.local.add({ kind: "local", id, directories: [directory], tags: [] })
        }
        for (const planner of ["default", "lab/planner"]) {
          await using project = await tmpdir()
          const directory = project.path
          await Bun.$`git init -q -b main`.cwd(directory).quiet()
          await Bun.$`git -c user.name=Test -c user.email=test@example.invalid -c commit.gpgSign=false commit --allow-empty -qm seed`
            .cwd(directory)
            .quiet()
          // The planner must be the first consumer of the project's provider catalog.
          const first = await api.workers.plan({ directory, planner, workers, prompt: "Build and test.", check: "git" })
          const deadline = Date.now() + 15_000
          let plan = first
          while (plan.state === "planning" && Date.now() < deadline) {
            await Bun.sleep(50)
            plan = await api.workers.reviewPlan({ id: first.id })
          }
          expect(plan.state).toBe("draft")
          expect(plan.tasks.map((task) => task.worker)).toEqual(workers)
        }
        expect(calls).toEqual(["primary", "planner"])
      })
    }),
  45_000,
)

it.live(
  "worker invitations enroll only the reserved identity after authentication, and cannot be replayed or revoke host access",
  () =>
    Effect.gen(function* () {
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const checkout = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const coordinator = yield* startServer(directory.path)
      const workerScope = yield* Scope.fork(yield* Scope.Scope)
      const host = yield* startServer(checkout.path).pipe(Effect.provideService(Scope.Scope, workerScope))
      const admin = OpenCode.make({ baseUrl: coordinator.base, headers: coordinator.headers })
      const guest = OpenCode.make({ baseUrl: coordinator.base })
      yield* Effect.promise(async () => {
        const page = await fetch(`${coordinator.base}/auth/worker`)
        expect(page.status).toBe(200)
        expect(page.headers.get("content-type")).toContain("text/html")
        expect(page.headers.get("referrer-policy")).toBe("no-referrer")
        expect(await page.text()).toContain("Join as a Redcode worker")
        await expect(guest.workers.invite({ id: "injected", tags: [] })).rejects.toThrow()
        const invitation = await admin.workers.invite({ id: "invited", tags: ["arm64"] })
        expect(invitation.code).toMatch(/^[A-Za-z0-9_-]{43}$/)
        const registration = { code: invitation.code, url: host.base, password: "wrong", directories: [checkout.path] }
        await expect(guest.workers.enroll(registration)).rejects.toThrow("authenticate")
        expect((await admin.workers.list()).workers).toHaveLength(0)
        const results = await Promise.allSettled([
          guest.workers.enroll({ ...registration, password: "secret" }),
          guest.workers.enroll({ ...registration, password: "secret" }),
        ])
        expect(results.filter((result) => result.status === "fulfilled")).toHaveLength(1)
        const snapshot = await admin.workers.list()
        expect(snapshot.workers).toHaveLength(1)
        expect(snapshot.workers[0]).toMatchObject({
          connection: "online",
          worker: { id: "invited", tags: ["arm64"], url: host.base, directories: [checkout.path] },
        })
        expect(JSON.stringify(snapshot)).not.toContain('"secret"')
        await expect(guest.workers.enroll({ ...registration, password: "secret" })).rejects.toThrow("already used")
        await expect(admin.workers.invite({ id: "invited", tags: [] })).rejects.toThrow("already registered")
        const revoke = await admin.workers.invite({ id: "revoked", tags: [] })
        await expect(guest.workers.revokeInvitation({ code: revoke.code })).rejects.toThrow()
        await admin.workers.revokeInvitation({ code: revoke.code })
        await expect(guest.workers.enroll({ ...registration, code: revoke.code })).rejects.toThrow("revoked")
        // Issuing a replacement invalidates the prior link for the same identity.
        const replaced = await admin.workers.invite({ id: "replacement", tags: [] })
        const replacement = await admin.workers.invite({ id: "replacement", tags: [] })
        await expect(guest.workers.enroll({ ...registration, code: replaced.code })).rejects.toThrow("revoked")
        // An invitation can never overwrite a worker registered through another path in the meantime.
        await admin.workers.add({
          id: "replacement",
          tags: ["original"],
          url: host.base,
          password: "secret",
          directories: [directory.path],
        })
        await expect(
          guest.workers.enroll({ ...registration, code: replacement.code, password: "secret" }),
        ).rejects.toThrow("already registered")
        expect(
          (await admin.workers.list()).workers.find((item) => item.worker.id === "replacement")?.worker.tags,
        ).toEqual(["original"])
        const expiring = await admin.workers.invite({ id: "expiring", tags: [] })
        try {
          setSystemTime(new Date(expiring.expiresAt + 1))
          await expect(guest.workers.enroll({ ...registration, code: expiring.code })).rejects.toThrow("expired")
        } finally {
          setSystemTime()
        }
        expect((await fetch(`${coordinator.base}/api/info`)).status).toBe(401)
        expect(
          (
            await fetch(`${coordinator.base}/api/info`, {
              headers: { authorization: `Basic ${btoa(`opencode:${invitation.code}`)}` },
            })
          ).status,
        ).toBe(401)
      })
      yield* Scope.close(workerScope, Exit.void)
      yield* Effect.promise(async () => {
        const deadline = Date.now() + 15_000
        for (;;) {
          if ((await admin.workers.list()).workers.every((item) => item.connection === "offline")) return
          if (Date.now() >= deadline) throw new Error("Coordinator did not refresh the disconnected workers")
          await Bun.sleep(50)
        }
      })
    }),
  30_000,
)

it.live(
  "native worker controls retain durable queue/steer identities and interrupt only the assigned harness",
  () =>
    Effect.gen(function* () {
      const checkout = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const llm = yield* TestLLM.Test.pipe(Effect.provide(TestLLM.testLayer()))
      yield* llm.always(TestLLM.hangAfter())
      const model = SessionRunnerModel.resolved(
        LanguageModel.make({ id: "worker-model", provider: "test", route: OpenAIChat.route }),
        {
          capabilities: { tools: true, input: ["text"], output: ["text"] },
          cost: [],
          limit: { context: 200_000, output: 8_192 },
        },
      )
      const context = yield* Layer.build(
        createRoutes(
          {
            password: "secret",
            database: { path: ":memory:" },
            workers: { directory: `${checkout.path}/coordinator` },
            config: { directory: checkout.path, global: false, project: false, content: '{"worktree":{"auto":false}}' },
            models: { fetch: false },
            fs: { filewatcher: false, fff: false },
          },
          () => [],
          [
            llmClient.replace(Layer.succeed(LLMClient.Service, llm)),
            SessionRunnerModel.node.replace(
              Layer.succeed(SessionRunnerModel.Service, { resolve: () => Effect.succeed(model) }),
            ),
          ],
        ).pipe(Layer.provide(HttpServer.layerServices)),
      )
      const handler = Context.get(context, HttpRouter.HttpRouter)
        .asHttpEffect()
        .pipe(HttpEffect.toWebHandlerWith(context))
      const server = Bun.serve({ hostname: "127.0.0.1", port: 0, fetch: handler })
      yield* Effect.addFinalizer(() => Effect.sync(() => server.stop(true)))
      const api = OpenCode.make({
        baseUrl: server.url.origin,
        headers: { authorization: `Basic ${btoa("opencode:secret")}` },
      })
      const sessionID = Session.ID.create()
      const messageID = SessionMessage.ID.create()
      const acquired = yield* Effect.promise(() =>
        api.workerLease.acquire({
          owner: "controls",
          holder: "controls-runtime",
          sessionID,
          messageID,
          directory: checkout.path,
        }),
      )
      if (acquired.state !== "acquired") throw new Error("Expected worker reservation")
      const fenced = {
        headers: {
          "x-redcode-worker-fence": JSON.stringify({
            owner: acquired.lease.owner,
            holder: acquired.lease.holder,
            generation: acquired.lease.generation,
          }),
        },
      }
      const session = yield* Effect.promise(() =>
        api.session.create({ id: sessionID, location: { directory: checkout.path } }, fenced),
      )
      yield* Effect.promise(() =>
        api.session.prompt({ sessionID: session.id, id: messageID, text: "Start assigned work" }, fenced),
      )
      yield* llm.wait(1)
      const input = {
        config: `${directory.path}/workers.json`,
        manifest: `${directory.path}/tasks.json`,
        report: `${directory.path}/report.json`,
        environment: { WORKER_PASSWORD: "secret" },
        coordinator: "controls-runtime",
      }
      yield* Effect.promise(async () => {
        await WorkerPool.add(input.config, {
          id: "first",
          url: server.url.origin,
          passwordEnv: "WORKER_PASSWORD",
          directories: [session.location.directory],
          tags: [],
        })
        await Bun.write(input.manifest, JSON.stringify({ tasks: [{ id: "assigned", prompt: "Start" }] }))
        await Bun.write(
          input.report,
          JSON.stringify({
            fingerprint: "fixture",
            tasks: [
              {
                id: "assigned",
                state: "running",
                worker: "first",
                url: server.url.origin,
                directory: session.location.directory,
                sessionID: session.id,
                messageID,
                leaseOwner: acquired.lease.owner,
                lease: acquired.lease,
              },
            ],
          }),
        )
      })
      const queueID = SessionMessage.ID.create()
      const steerID = SessionMessage.ID.create()
      yield* Effect.promise(async () => {
        await WorkerPool.control(input, {
          kind: "prompt",
          task: "assigned",
          id: queueID,
          text: "Later",
          delivery: "queue",
        })
        await WorkerPool.control(input, {
          kind: "prompt",
          task: "assigned",
          id: queueID,
          text: "Ignored duplicate",
          delivery: "steer",
        })
        await WorkerPool.control(input, {
          kind: "prompt",
          task: "assigned",
          id: steerID,
          text: "Change direction",
          delivery: "steer",
        })
        await expect(WorkerPool.control(input, { kind: "interrupt", task: "unrelated" })).rejects.toThrow(
          "no live assigned",
        )
      })
      const pending = yield* Effect.promise(() => api.session.inbox.list({ sessionID: session.id }))
      expect(
        pending.map((item) => ({
          id: item.id,
          delivery: item.delivery,
          text: item.type === "user" ? item.payload.text : undefined,
        })),
      ).toEqual([
        { id: queueID, delivery: "queue", text: "Later" },
        { id: steerID, delivery: "steer", text: "Change direction" },
      ])
      yield* Effect.promise(() => WorkerPool.control(input, { kind: "interrupt", task: "assigned" }))
      expect((yield* Effect.promise(() => api.session.get({ sessionID: session.id }))).outcome).toBe("interrupted")
      yield* Effect.promise(async () => {
        await expect(
          WorkerPool.control(input, {
            kind: "prompt",
            task: "assigned",
            id: SessionMessage.ID.create(),
            text: "Must not restart",
            delivery: "steer",
          }),
        ).rejects.toThrow("already completed")
      })
    }),
  20_000,
)

it.live(
  "the coordinator answers only pending requests belonging to the recorded worker assignment",
  () =>
    Effect.gen(function* () {
      const checkout = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const context = yield* Layer.build(
        createRoutes(
          {
            password: "secret",
            database: { path: ":memory:" },
            workers: { directory: `${checkout.path}/coordinator` },
            config: { directory: checkout.path, global: false, project: false, content: "{}" },
            models: { fetch: false },
            fs: { filewatcher: false, fff: false },
          },
          () => [],
        ).pipe(Layer.provide(HttpServer.layerServices)),
      )
      const handler = Context.get(context, HttpRouter.HttpRouter)
        .asHttpEffect()
        .pipe(HttpEffect.toWebHandlerWith(context))
      const server = Bun.serve({ hostname: "127.0.0.1", port: 0, fetch: handler })
      yield* Effect.addFinalizer(() => Effect.sync(() => server.stop(true)))
      const headers = { authorization: `Basic ${btoa("opencode:secret")}` }
      const api = OpenCode.make({ baseUrl: server.url.origin, headers })
      const locations = Context.get(context, LocationServiceMap.Service)
      const beforeLocations = Array.from(yield* RcMap.keys(locations.rcMap))
      const empty = yield* Effect.promise(() => api.server.attention())
      expect(empty).toEqual({ data: [], unavailable: [] })
      expect(Array.from(yield* RcMap.keys(locations.rcMap))).toEqual(beforeLocations)
      const one = yield* Effect.promise(() =>
        api.session.create({ title: "Assigned", location: { directory: checkout.path } }),
      )
      const other = yield* Effect.promise(() =>
        api.session.create({ title: "Unrelated", location: { directory: checkout.path } }),
      )
      const placement = yield* locations.contextEffect(Schema.decodeUnknownSync(Session.Info)(one).location)
      const forms = Context.get(placement, Form.Service)
      const permissions = Context.get(placement, Permission.Service)
      const permission = yield* permissions.ask({
        sessionID: Session.ID.make(one.id),
        action: "edit",
        resources: ["assigned.txt"],
        force: true,
      })
      const own = yield* forms.create({
        sessionID: one.id,
        title: "Assigned question",
        metadata: { kind: "question" },
        fields: [{ key: "choice", type: "string", title: "Choice", required: true }],
      })
      const unrelated = yield* forms.create({
        sessionID: other.id,
        title: "Other question",
        metadata: { kind: "question" },
        fields: [{ key: "choice", type: "string", title: "Choice", required: true }],
      })
      const secret = yield* forms.create({
        sessionID: one.id,
        title: "Credentials",
        metadata: { kind: "vault" },
        fields: [{ key: "secret", type: "string" }],
      })
      const config = `${directory.path}/workers.json`
      const manifest = `${directory.path}/tasks.json`
      const report = `${directory.path}/report.json`
      const input = {
        config,
        manifest,
        report,
        environment: { WORKER_PASSWORD: "secret" },
        coordinator: "answers-runtime",
      }
      const task = {
        id: "assigned",
        state: "waiting" as const,
        worker: "first",
        url: server.url.origin,
        sessionID: one.id,
        directory: one.location.directory,
      }
      const acquired = yield* Effect.promise(() =>
        api.workerLease.acquire({
          owner: "answers",
          holder: "answers-runtime",
          sessionID: one.id,
          messageID: SessionMessage.ID.create(),
          directory: one.location.directory,
        }),
      )
      if (acquired.state !== "acquired") throw new Error("Expected worker reservation")
      Object.assign(task, {
        lease: acquired.lease,
        leaseOwner: acquired.lease.owner,
        messageID: acquired.lease.messageID,
      })
      yield* Effect.promise(async () => {
        await WorkerPool.add(config, {
          id: "first",
          url: server.url.origin,
          passwordEnv: "WORKER_PASSWORD",
          directories: [one.location.directory],
          tags: [],
        })
        await Bun.write(manifest, JSON.stringify({ tasks: [{ id: "assigned", prompt: "Test" }] }))
        await Bun.write(report, JSON.stringify({ fingerprint: "fixture", tasks: [task] }))
      })
      const all = Schema.decodeUnknownSync(Attention.Snapshot)(yield* Effect.promise(() => api.server.attention()))
      expect(all.data.map((entry) => entry.session.id).sort()).toEqual([one.id, other.id].sort())
      const inbox = yield* Effect.promise(() => WorkerPool.attention(input))
      expect(inbox.unavailable).toEqual([])
      expect(inbox.data.map((entry) => entry.attention.session.id)).toEqual([one.id])
      expect(inbox.data[0]!.attention.permissions.map((request) => request.id)).toEqual([permission.id])
      expect(inbox.data[0]!.attention.forms.map((form) => form.id).sort()).toEqual([own.id, secret.id].sort())
      yield* Effect.promise(async () => {
        await expect(
          WorkerPool.answer(input, {
            kind: "question",
            task: "assigned",
            formID: unrelated.id,
            answer: { choice: "wrong" },
          }),
        ).rejects.toThrow("no longer waiting")
        await expect(
          WorkerPool.answer(input, {
            kind: "question",
            task: "assigned",
            formID: secret.id,
            answer: { secret: "forbidden" },
          }),
        ).rejects.toThrow("no longer waiting")
        await expect(WorkerPool.answer(input, { kind: "cancel", task: "unknown", formID: own.id })).rejects.toThrow(
          "no live assigned",
        )
        await WorkerPool.answer(input, {
          kind: "permission",
          task: "assigned",
          requestID: permission.id,
          decision: "once",
        })
        await WorkerPool.answer(input, {
          kind: "question",
          task: "assigned",
          formID: own.id,
          answer: { choice: "correct" },
        })
        await expect(
          WorkerPool.answer(input, {
            kind: "question",
            task: "assigned",
            formID: own.id,
            answer: { choice: "repeat" },
          }),
        ).rejects.toThrow("no longer waiting")
      })
      expect(yield* forms.state(own.id)).toMatchObject({ status: "answered", answer: { choice: "correct" } })
      expect(yield* forms.state(unrelated.id)).toEqual({ status: "pending" })
      const registration = (yield* Effect.promise(() => WorkerPool.readConfig(config))).workers[0]!
      const health = yield* Effect.promise(() => WorkerPool.health(registration, input.environment))
      expect(ServerCapabilities.supports(health.capabilities, ServerCapabilities.Feature.memoryCaptures)).toBe(true)
      const resources = Schema.decodeUnknownSync(HostResources.Snapshot)(
        yield* Effect.promise(() => WorkerPool.resources(registration, input.environment)),
      )
      expect(resources.process.pid).toBe(process.pid)
      expect(resources.cpu.utilization).toBeNull()
      const memory = yield* Effect.promise(() => WorkerPool.memory(registration, input.environment))
      expect(memory.sampledAt).toBeGreaterThan(0)
      expect(Array.isArray(memory.entries)).toBe(true)
      const capture = yield* Effect.promise(() =>
        WorkerPool.startMemoryCapture(registration, input.environment, {
          kind: "samples",
          target: { kind: "server" },
          durationMs: 1_000,
          retentionMs: 60_000,
        }),
      )
      const completed = yield* Effect.promise(async () => {
        for (let attempt = 0; attempt < 100; attempt++) {
          const current = (await WorkerPool.memoryCaptures(registration, input.environment)).find(
            (item) => item.id === capture.id,
          )
          if (current && current.state !== "pending" && current.state !== "running") return current
          await Bun.sleep(25)
        }
        throw new Error("remote diagnostic capture did not settle")
      })
      expect(completed.state).toBe("completed")
      const bundle = JSON.parse(
        new TextDecoder().decode(
          yield* Effect.promise(() => WorkerPool.downloadMemoryCapture(registration, input.environment, capture.id)),
        ),
      )
      expect(bundle).toMatchObject({ format: "redcode.process-samples.v1", target: { kind: "server" } })
      yield* Effect.promise(() => WorkerPool.deleteMemoryCapture(registration, input.environment, capture.id))
      expect(
        (yield* Effect.promise(() => WorkerPool.memoryCaptures(registration, input.environment))).some(
          (item) => item.id === capture.id,
        ),
      ).toBe(false)
      yield* Effect.promise(() =>
        Bun.write(report, JSON.stringify({ fingerprint: "fixture", tasks: [{ ...task, directory: "/different" }] })),
      )
      expect((yield* Effect.promise(() => WorkerPool.attention(input))).unavailable).toEqual(["assigned"])
    }),
  20_000,
)

it.live(
  "worker pool assigns independent Sessions to two actual Redcode servers",
  () =>
    Effect.gen(function* () {
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const firstDirectory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const secondDirectory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const first = yield* startServer(firstDirectory.path)
      const second = yield* startServer(secondDirectory.path)
      const config = `${directory.path}/workers.json`
      const manifest = `${directory.path}/tasks.json`
      const report = `${directory.path}/report.json`
      yield* Effect.promise(async () => {
        await WorkerPool.add(config, {
          id: "first",
          url: first.base,
          passwordEnv: "WORKER_PASSWORD",
          directories: [firstDirectory.path],
          tags: [],
        })
        await WorkerPool.add(config, {
          id: "second",
          url: second.base,
          passwordEnv: "WORKER_PASSWORD",
          directories: [secondDirectory.path],
          tags: [],
        })
        await Bun.write(
          manifest,
          JSON.stringify({
            tasks: [
              { id: "one", worker: "first", prompt: "Summarize the checkout" },
              { id: "two", worker: "second", prompt: "Summarize the checkout" },
            ],
          }),
        )
      })
      const result = yield* Effect.promise(() =>
        WorkerPool.run({
          config,
          manifest,
          report,
          environment: { WORKER_PASSWORD: "secret" },
          timeoutMs: 2_000,
          pollMs: 20,
        }),
      )
      expect(result.tasks.map((task) => task.worker)).toEqual(["first", "second"])
      const firstClient = OpenCode.make({ baseUrl: first.base, headers: first.headers })
      const secondClient = OpenCode.make({ baseUrl: second.base, headers: second.headers })
      const one = result.tasks[0]!
      const two = result.tasks[1]!
      expect(
        (yield* Effect.promise(() => firstClient.session.get({ sessionID: one.sessionID! }))).location.directory,
      ).toBe(firstDirectory.path)
      expect(
        (yield* Effect.promise(() => secondClient.session.get({ sessionID: two.sessionID! }))).location.directory,
      ).toBe(secondDirectory.path)
      yield* Effect.promise(async () => {
        await expect(firstClient.session.get({ sessionID: two.sessionID! })).rejects.toThrow()
      })
      yield* Effect.promise(async () => {
        await expect(secondClient.session.get({ sessionID: one.sessionID! })).rejects.toThrow()
      })
      // These test hosts have no configured LLM provider. Admission/execution failure must never be called success.
      expect(result.tasks.every((task) => task.state !== "succeeded")).toBe(true)
    }),
  20_000,
)

it.live(
  "worker pool completes agents through real HTTP handlers and independent LLM runners",
  () =>
    Effect.gen(function* () {
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const hosts = yield* Effect.forEach(["first", "second"], (id) =>
        Effect.gen(function* () {
          const checkout = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
          const llm = yield* TestLLM.Test.pipe(Effect.provide(TestLLM.testLayer()))
          if (id === "first") {
            yield* Effect.promise(async () => {
              await Bun.write(`${checkout.path}/result.txt`, "before\n")
              for (const args of [
                ["init", "-q"],
                ["add", "."],
              ]) {
                const child = Bun.spawn(["git", "-c", "core.fsmonitor=false", ...args], {
                  cwd: checkout.path,
                  stdout: "ignore",
                  stderr: "pipe",
                })
                const [code, stderr] = await Promise.all([child.exited, new Response(child.stderr).text()])
                if (code) throw new Error(stderr)
              }
            })
            yield* llm.push(
              TestLLM.tool("worker_write", "write", { path: "result.txt", content: "worker result\n" }),
              TestLLM.text(`Completed on ${id}`, id),
            )
          }
          if (id === "second") yield* llm.always(TestLLM.text(`Completed on ${id}`, id))
          const model = SessionRunnerModel.resolved(
            LanguageModel.make({ id: "worker-model", provider: "test", route: OpenAIChat.route }),
            {
              capabilities: { tools: true, input: ["text"], output: ["text"] },
              cost: [],
              limit: { context: 200_000, output: 8_192 },
            },
          )
          const context = yield* Layer.build(
            createRoutes(
              {
                password: "secret",
                database: { path: ":memory:" },
                workers: { directory: `${checkout.path}/coordinator` },
                config: {
                  directory: checkout.path,
                  global: false,
                  project: false,
                  content: '{"worktree":{"auto":false}}',
                },
                models: { fetch: false },
                fs: { filewatcher: false, fff: false },
              },
              () => [],
              [
                llmClient.replace(Layer.succeed(LLMClient.Service, llm)),
                SessionRunnerModel.node.replace(
                  Layer.succeed(SessionRunnerModel.Service, { resolve: () => Effect.succeed(model) }),
                ),
              ],
            ).pipe(Layer.provide(HttpServer.layerServices)),
          )
          const handler = Context.get(context, HttpRouter.HttpRouter)
            .asHttpEffect()
            .pipe(HttpEffect.toWebHandlerWith(context))
          const server = Bun.serve({
            hostname: "127.0.0.1",
            port: 0,
            fetch(request) {
              if (request.headers.get("authorization") !== `Basic ${btoa("opencode:secret")}`)
                return Response.json({}, { status: 401 })
              return handler(request)
            },
          })
          yield* Effect.addFinalizer(() =>
            Effect.sync(() => {
              server.stop(true)
            }),
          )
          return { id, llm, url: server.url.origin, directory: checkout.path }
        }),
      )
      const config = `${directory.path}/workers.json`
      const manifest = `${directory.path}/tasks.json`
      const report = `${directory.path}/report.json`
      yield* Effect.promise(async () => {
        await Promise.all(
          hosts.map((host) =>
            WorkerPool.add(config, {
              id: host.id,
              url: host.url,
              passwordEnv: "WORKER_PASSWORD",
              directories: [host.directory],
              tags: [],
            }),
          ),
        )
        await Bun.write(
          manifest,
          JSON.stringify({
            tasks: hosts.map((host) => ({ id: host.id, worker: host.id, prompt: "Report completion" })),
          }),
        )
      })
      const result = yield* Effect.promise(() =>
        WorkerPool.run({
          config,
          manifest,
          report,
          environment: { WORKER_PASSWORD: "secret" },
          timeoutMs: 5_000,
          pollMs: 20,
        }),
      )
      expect(result.tasks.map((task) => task.state)).toEqual(["succeeded", "succeeded"])
      expect(result.tasks.map((task) => task.text)).toEqual(["Completed on first", "Completed on second"])
      for (const host of hosts) expect((yield* host.llm.requests()).length).toBeGreaterThan(0)
      const first = hosts[0]!
      yield* Effect.promise(() => Bun.write(`${first.directory}/result.txt`, "later unrelated edit\n"))
      const artifact = yield* Effect.promise(() =>
        WorkerPool.collect({
          config,
          manifest,
          report,
          task: "first",
          output: `${directory.path}/collected`,
          environment: { WORKER_PASSWORD: "secret" },
        }),
      )
      expect(artifact.files.map((file) => file.file)).toEqual(["result.txt"])
      const patch = yield* Effect.promise(() => Bun.file(`${directory.path}/collected/changes.patch`).text())
      expect(patch).toContain("+worker result")
      expect(patch).not.toContain("later unrelated edit")
      expect(yield* Effect.promise(() => Bun.file(`${first.directory}/result.txt`).text())).toBe(
        "later unrelated edit\n",
      )

      // Acknowledged wakeups drain durable input without duplicating admission or interrupting an active drain.
      const api = OpenCode.make({ baseUrl: first.url, headers: { authorization: `Basic ${btoa("opencode:secret")}` } })
      yield* first.llm.always(TestLLM.text("Awake", "awake"))
      const session = yield* Effect.promise(() =>
        api.session.create({ title: "Wake test", location: { directory: first.directory } }),
      )
      const messageID = SessionMessage.ID.create()
      const before = (yield* first.llm.requests()).length
      yield* Effect.promise(() =>
        api.session.prompt({ sessionID: session.id, id: messageID, text: "Resume durable work", resume: false }),
      )
      expect((yield* first.llm.requests()).length).toBe(before)
      expect((yield* Effect.promise(() => api.session.inbox.list({ sessionID: session.id }))).length).toBe(1)
      yield* Effect.promise(() =>
        Promise.all([api.session.wake({ sessionID: session.id }), api.session.wake({ sessionID: session.id })]),
      )
      yield* Effect.promise(async () => {
        const deadline = Date.now() + 5_000
        while (!(await api.session.get({ sessionID: session.id })).outcome) {
          if (Date.now() > deadline) throw new Error("Woken Session did not finish")
          await Bun.sleep(20)
        }
        await api.session.prompt({ sessionID: session.id, id: messageID, text: "Ignored duplicate", resume: false })
        await api.session.wake({ sessionID: session.id })
        await Bun.sleep(100)
      })
      expect((yield* first.llm.requests()).length).toBe(before + 1)
      expect((yield* Effect.promise(() => api.session.inbox.list({ sessionID: session.id }))).length).toBe(0)
      yield* Effect.promise(async () => {
        await expect(api.session.wake({ sessionID: Session.ID.create() })).rejects.toThrow()
      })
      yield* Effect.promise(async () => {
        await expect(OpenCode.make({ baseUrl: first.url }).session.wake({ sessionID: session.id })).rejects.toThrow()
      })
    }),
  20_000,
)

it.live(
  "registers a native slot on the running server without saving its listening address or password",
  () =>
    Effect.gen(function* () {
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const host = yield* startServer(directory.path)
      const api = OpenCode.make({ baseUrl: host.base, headers: host.headers })
      const status = yield* Effect.promise(() =>
        api.workers.local.add({ kind: "local", id: "self", directories: [directory.path], tags: [] }),
      )
      expect(status.worker.kind).toBe("local")
      expect(status.connection).toBe("online")
      const registry = yield* Effect.promise(() => Bun.file(`${directory.path}/coordinator/workers.json`).json())
      expect(registry).toEqual({ workers: [{ kind: "local", id: "self", directories: [directory.path], tags: [] }] })
      expect(JSON.stringify(registry)).not.toContain("secret")
      expect(JSON.stringify(registry)).not.toContain(host.base)
      expect((yield* Effect.promise(() => api.workers.resources({ id: "self" }))).process.pid).toBe(process.pid)
      yield* Effect.promise(async () => {
        await expect(
          api.workers.local.add({ kind: "local", id: "duplicate", directories: [directory.path + "/."], tags: [] }),
        ).rejects.toThrow("already registered")
        await expect(
          OpenCode.make({ baseUrl: host.base }).workers.local.add({
            kind: "local",
            id: "unauthorized",
            directories: [directory.path],
            tags: [],
          }),
        ).rejects.toThrow()
      })
      yield* Effect.promise(() => api.workers.remove({ id: "self" }))
      expect((yield* Effect.promise(() => api.workers.list())).workers).toHaveLength(0)
    }),
  20_000,
)

it.live(
  "executes local native batches through the same Session runtime and serializes each checkout",
  () =>
    Effect.gen(function* () {
      const directory = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const first = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const second = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const llm = yield* TestLLM.Test.pipe(Effect.provide(TestLLM.testLayer()))
      yield* llm.always(TestLLM.hangAfter())
      const model = SessionRunnerModel.resolved(
        LanguageModel.make({ id: "local-model", provider: "test", route: OpenAIChat.route }),
        {
          capabilities: { tools: true, input: ["text"], output: ["text"] },
          cost: [],
          limit: { context: 200_000, output: 8_192 },
        },
      )
      const listener = { server: undefined as ReturnType<typeof Bun.serve> | undefined }
      const context = yield* Layer.build(
        createRoutes(
          {
            password: "secret",
            database: { path: ":memory:" },
            workers: { directory: `${directory.path}/coordinator` },
            config: {
              directory: directory.path,
              global: false,
              project: false,
              content: '{"worktree":{"auto":false}}',
            },
            models: { fetch: false },
            fs: { filewatcher: false, fff: false },
          },
          () => [],
          [
            llmClient.replace(Layer.succeed(LLMClient.Service, llm)),
            SessionRunnerModel.node.replace(
              Layer.succeed(SessionRunnerModel.Service, { resolve: () => Effect.succeed(model) }),
            ),
          ],
          { workerConnection: { url: () => listener.server!.url.origin, ready: () => !!listener.server } },
        ).pipe(Layer.provide(HttpServer.layerServices)),
      )
      const handler = Context.get(context, HttpRouter.HttpRouter)
        .asHttpEffect()
        .pipe(HttpEffect.toWebHandlerWith(context))
      const server = Bun.serve({ hostname: "127.0.0.1", port: 0, fetch: handler })
      listener.server = server
      yield* Effect.addFinalizer(() => Effect.sync(() => server.stop(true)))
      const api = OpenCode.make({
        baseUrl: server.url.origin,
        headers: { authorization: `Basic ${btoa("opencode:secret")}` },
      })
      yield* Effect.promise(async () => {
        await api.workers.local.add({ kind: "local", id: "first", directories: [first.path], tags: [] })
        await api.workers.local.add({ kind: "local", id: "second", directories: [second.path], tags: [] })
      })
      const batch = yield* Effect.promise(() =>
        api.workers.submit({
          tasks: [
            { id: "one", worker: "first", prompt: "First task" },
            { id: "two", worker: "second", prompt: "Second task" },
            { id: "three", worker: "first", prompt: "Queued task" },
          ],
        }),
      )
      yield* llm.wait(2)
      const running = (yield* Effect.promise(() => api.workers.list())).batches.find((item) => item.id === batch.id)!
      const assigned = running.report!.tasks.filter((item) => item.sessionID)
      expect(assigned.map((item) => item.id)).toEqual(["one", "two"])
      expect(running.report!.tasks.find((item) => item.id === "three")!.state).toBe("queued")
      expect(assigned.map((item) => item.url)).toEqual(["local", "local"])
      yield* Effect.promise(async () => {
        await expect(api.workers.remove({ id: "first" })).rejects.toThrow("active tasks")
        await expect(
          api.workers.local.add({ kind: "local", id: "duplicate-slot", directories: [first.path], tags: [] }),
        ).rejects.toThrow("already registered")
        const added = await api.workers.local.add({
          kind: "local",
          id: "while-busy",
          directories: [directory.path],
          tags: [],
        })
        expect(added.worker.id).toBe("while-busy")
        await api.workers.remove({ id: "while-busy" })
      })
      yield* llm.always(TestLLM.text("Native result", "native-result"))
      yield* Effect.promise(() => api.workers.control({ id: batch.id, payload: { kind: "interrupt", task: "one" } }))
      yield* llm.wait(3)
      const final = yield* Effect.promise(async () => {
        const deadline = Date.now() + 10_000
        for (;;) {
          const current = (await api.workers.list()).batches.find((item) => item.id === batch.id)!
          if (current.report?.tasks.find((item) => item.id === "three")?.state === "succeeded") return current
          if (Date.now() > deadline) throw new Error("Local queued task did not complete")
          await Bun.sleep(20)
        }
      })
      const queued = final.report!.tasks.find((item) => item.id === "three")!
      expect(queued.directory).toBe(first.path)
      expect(queued.sessionID).not.toBe(assigned[0].sessionID)
      expect((yield* Effect.promise(() => api.session.get({ sessionID: queued.sessionID! }))).outcome).toBe("succeeded")
      const artifact = yield* Effect.promise(() => api.workers.collect({ id: batch.id, task: "three" }))
      expect(artifact.task.messageID).toBe(queued.messageID)
      expect(artifact.task.text).toContain("Native result")
      yield* Effect.promise(() => api.workers.control({ id: batch.id, payload: { kind: "interrupt", task: "two" } }))
    }),
  30_000,
)
