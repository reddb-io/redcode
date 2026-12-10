import { Effect, Option } from "effect"
import { Service } from "@opencode/client/effect/service"
import { OpenCode } from "@opencode/client/promise"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServerConnection } from "../../../services/server-connection"
import { parseInvitation } from "../../../workers/enrollment"
import {
  readTunnelTokenFile,
  runWorkerTunnelClient,
  startTunnelHealthServer,
  writeTunnelTokenFile,
} from "../../../workers/tunnel-client"

export default Runtime.handler(
  Commands.commands.workers.commands.connect,
  Effect.fn("cli.workers.connect")(function* (input) {
    yield* Effect.scoped(
      Effect.gen(function* () {
        const tokenFile = Option.getOrUndefined(input.tokenFile) ?? process.env.REDCODE_WORKER_TOKEN_FILE
        const saved = tokenFile ? yield* Effect.tryPromise(() => readTunnelTokenFile(tokenFile)) : undefined

        const invitationArg = Option.getOrUndefined(input.invitation) ?? process.env.REDCODE_WORKER_INVITATION
        const parsed =
          !saved && invitationArg ? yield* Effect.try(() => parseInvitation(invitationArg)) : undefined
        const coordinator =
          saved?.coordinator ??
          parsed?.coordinator ??
          Option.getOrUndefined(input.coordinator) ??
          process.env.REDCODE_COORDINATOR_URL
        if (!coordinator)
          return yield* Effect.fail(new Error("Provide an invitation link or --coordinator with --id and --token"))

        const workerId = saved?.workerId ?? Option.getOrUndefined(input.id) ?? process.env.REDCODE_WORKER_ID
        const token = saved?.token ?? Option.getOrUndefined(input.token) ?? process.env.REDCODE_WORKER_TOKEN
        if (!parsed && (!workerId || !token))
          return yield* Effect.fail(
            new Error("Provide an invitation link, a saved --token-file, or --coordinator with --id and --token"),
          )

        const resolved = yield* ServerConnection.resolve({ standalone: input.standalone })
        const localHeaders: Record<string, string> = { ...(Service.headers(resolved.endpoint) ?? {}) }
        const local = OpenCode.make({ baseUrl: resolved.endpoint.url, headers: localHeaders })

        const directory = Option.getOrUndefined(input.directory) ?? process.env.REDCODE_WORKER_DIRECTORY ?? process.cwd()
        const location = parsed
          ? yield* Effect.tryPromise(() => local.location.get({ location: { directory } }))
          : undefined

        const status = { connected: false, workerId }
        const healthPort = Option.getOrUndefined(input.healthPort)
        const health = healthPort ? startTunnelHealthServer(healthPort, () => status) : undefined
        if (health) {
          yield* Effect.addFinalizer(() => Effect.sync(() => health.stop()))
          process.stdout.write(`Worker health probes listening on :${health.port} (/healthz, /readyz).\n`)
        }

        const controller = new AbortController()
        const stop = () => controller.abort()
        process.once("SIGINT", stop)
        process.once("SIGTERM", stop)

        try {
          yield* Effect.tryPromise(() =>
            runWorkerTunnelClient({
              coordinator,
              invitationCode: parsed?.code,
              workerId,
              token,
              directories: location ? [location.directory] : undefined,
              localUrl: resolved.endpoint.url,
              localHeaders,
              reconnect: true,
              signal: controller.signal,
              onWelcome: (info) => {
                status.connected = true
                status.workerId = info.workerId
                process.stdout.write(`Connected tunnel worker ${info.workerId} to ${coordinator}.\n`)
                if (info.token && tokenFile) {
                  void writeTunnelTokenFile(tokenFile, {
                    coordinator,
                    workerId: info.workerId,
                    token: info.token,
                  })
                    .then(() => process.stdout.write(`Saved reconnect credentials to ${tokenFile}.\n`))
                    .catch((error: unknown) =>
                      process.stderr.write(
                        `Warning: failed to persist reconnect token to ${tokenFile}: ${error instanceof Error ? error.message : String(error)}\n`,
                      ),
                    )
                } else if (info.token) {
                  process.stdout.write(
                    `Reconnect token (save as REDCODE_WORKER_TOKEN for restarts): ${info.token}\n`,
                  )
                }
              },
              onDisconnect: (detail) => {
                status.connected = false
                if (!controller.signal.aborted)
                  process.stderr.write(`Tunnel disconnected (${detail}); reconnecting...\n`)
              },
            }),
          )
        } finally {
          process.off("SIGINT", stop)
          process.off("SIGTERM", stop)
        }
      }),
    )
  }),
)
