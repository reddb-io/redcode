import { expect } from "bun:test"
import { OpenCode } from "@opencode/client/promise"
import { Effect, Exit, Scope } from "effect"
import { HttpServer } from "effect/unstable/http"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { it } from "../../core/test/lib/effect"
import { runWorkerTunnelClient } from "../../cli/src/workers/tunnel-client"
import { ServerProcess } from "../src/process"

const startServer = Effect.fnUntraced(function* (directory: string) {
  const server = yield* ServerProcess.start<never, never>({
    hostname: "127.0.0.1",
    port: 0,
    password: "secret",
    app: { version: "test" },
    workers: { directory: `${directory}/coordinator` },
    database: { path: ":memory:" },
    config: { directory, global: false, project: false, content: "{}" },
    models: { fetch: false },
    fs: { filewatcher: false, fff: false },
  })
  return {
    base: HttpServer.formatAddress(server.address),
    headers: { authorization: `Basic ${btoa("opencode:secret")}` },
  }
})

it.live(
  "allows submitting concurrent batches and adding/removing idle workers while batches are active",
  () =>
    Effect.gen(function* () {
      const root = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const dirA = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const dirB = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const dirC = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))

      const coordinator = yield* startServer(root.path)
      const workerA = yield* startServer(dirA.path)
      const workerB = yield* startServer(dirB.path)
      const workerC = yield* startServer(dirC.path)

      const admin = OpenCode.make({ baseUrl: coordinator.base, headers: coordinator.headers })
      yield* Effect.promise(async () => {
        await admin.workers.add({
          id: "worker-a",
          tags: ["alpha"],
          url: workerA.base,
          password: "secret",
          directories: [dirA.path],
        })
        await admin.workers.add({
          id: "worker-b",
          tags: ["beta"],
          url: workerB.base,
          password: "secret",
          directories: [dirB.path],
        })

        // Submit two independent batches back-to-back without waiting for batch 1 to become terminal.
        const first = await admin.workers.submit({
          tasks: [{ id: "task-a", prompt: "say ok", tags: ["alpha"] }],
        })
        const second = await admin.workers.submit({
          tasks: [{ id: "task-b", prompt: "say ok", tags: ["beta"] }],
        })
        expect(first.id).not.toBe(second.id)

        // Adding a new idle worker while batches exist must succeed.
        const added = await admin.workers.add({
          id: "worker-c",
          tags: ["gamma"],
          url: workerC.base,
          password: "secret",
          directories: [dirC.path],
        })
        expect(added.worker.id).toBe("worker-c")

        // Removing an idle worker not targeted by any active batch must succeed.
        await admin.workers.remove({ id: "worker-c" })
        const snapshot = await admin.workers.list()
        expect(snapshot.workers.map((item) => item.worker.id).sort()).toEqual(["worker-a", "worker-b"])
        expect(snapshot.batches.length).toBeGreaterThanOrEqual(2)
      })
    }),
  30_000,
)

it.live(
  "enrolls, probes, reconnects, and revokes a NAT/K8s worker over an outbound reverse WebSocket tunnel",
  () =>
    Effect.gen(function* () {
      const coordDir = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const podDir = yield* Effect.acquireDisposable(Effect.promise(() => tmpdir()))
      const coordinator = yield* startServer(coordDir.path)
      const podScope = yield* Scope.fork(yield* Scope.Scope)
      const podServer = yield* startServer(podDir.path).pipe(Effect.provideService(Scope.Scope, podScope))
      const admin = OpenCode.make({ baseUrl: coordinator.base, headers: coordinator.headers })

      yield* Effect.promise(async () => {
        const invitation = await admin.workers.invite({ id: "rpi-01", tags: ["k8s", "arm64"] })

        const firstAbort = new AbortController()
        let issuedToken = ""
        let welcomed = false
        const welcomeReady = new Promise<void>((resolve) => {
          void runWorkerTunnelClient({
            coordinator: coordinator.base,
            invitationCode: invitation.code,
            directories: [podDir.path],
            localUrl: podServer.base,
            localHeaders: podServer.headers,
            reconnect: false,
            signal: firstAbort.signal,
            onWelcome: (info) => {
              expect(info.workerId).toBe("rpi-01")
              issuedToken = info.token ?? ""
              welcomed = true
              resolve()
            },
          })
        })
        await welcomeReady
        expect(welcomed).toBe(true)
        expect(issuedToken.length).toBeGreaterThan(20)

        // The scoped worker token must NEVER authorize coordinator admin endpoints.
        const unauthorized = await fetch(`${coordinator.base}/api/info`, {
          headers: { authorization: `Basic ${btoa(`opencode:${issuedToken}`)}` },
        })
        expect(unauthorized.status).toBe(401)

        // Probe the worker over the reverse WebSocket tunnel.
        const online = await admin.workers.probe({ id: "rpi-01" })
        expect(online.connection).toBe("online")
        expect(online.worker.kind).toBe("tunnel")
        expect(online.worker.tags).toEqual(["k8s", "arm64"])
        expect(JSON.stringify(online)).not.toContain(issuedToken)

        // Disconnect the first tunnel and confirm probe sees offline.
        firstAbort.abort()
        const deadline = Date.now() + 5_000
        let offline = false
        while (Date.now() < deadline) {
          const status = await admin.workers.probe({ id: "rpi-01" })
          if (status.connection === "offline") {
            offline = true
            break
          }
          await Bun.sleep(50)
        }
        expect(offline).toBe(true)

        // Reconnect using ONLY the scoped reconnect token (no new invitation).
        const secondAbort = new AbortController()
        const reconnected = new Promise<void>((resolve) => {
          void runWorkerTunnelClient({
            coordinator: coordinator.base,
            workerId: "rpi-01",
            token: issuedToken,
            localUrl: podServer.base,
            localHeaders: podServer.headers,
            reconnect: false,
            signal: secondAbort.signal,
            onWelcome: (info) => {
              expect(info.workerId).toBe("rpi-01")
              resolve()
            },
          })
        })
        await reconnected
        const backOnline = await admin.workers.probe({ id: "rpi-01" })
        expect(backOnline.connection).toBe("online")

        // Removing the worker revokes the token and disconnects the tunnel.
        await admin.workers.remove({ id: "rpi-01" })
        secondAbort.abort()
        expect((await admin.workers.list()).workers).toHaveLength(0)
      })

      yield* Scope.close(podScope, Exit.void)
    }),
  30_000,
)
