import { Effect, Option } from "effect"
import { Service } from "@opencode/client/effect/service"
import { OpenCode } from "@opencode/client/promise"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { ServiceConfig } from "../../../services/service-config"
import { parseInvitation } from "../../../workers/enrollment"
import { runWorkerTunnelClient } from "../../../workers/tunnel-client"

export default Runtime.handler(
  Commands.commands.workers.commands.connect,
  Effect.fn("cli.workers.connect")(function* (input) {
    const config = yield* ServiceConfig.read()
    if (config.disabled) return yield* Effect.fail(new Error("Enable the background service before connecting a worker"))
    const endpoint = yield* Service.ensure(yield* ServiceConfig.options())
    const localHeaders: Record<string, string> = { ...(Service.headers(endpoint) ?? {}) }
    const local = OpenCode.make({ baseUrl: endpoint.url, headers: localHeaders })

    const invitationArg = Option.getOrUndefined(input.invitation)
    const parsed = invitationArg ? yield* Effect.try(() => parseInvitation(invitationArg)) : undefined
    const coordinator = parsed?.coordinator ?? Option.getOrUndefined(input.coordinator)
    if (!coordinator)
      return yield* Effect.fail(new Error("Provide an invitation link or --coordinator with --id and --token"))

    const workerId = Option.getOrUndefined(input.id)
    const token = Option.getOrUndefined(input.token) ?? process.env.REDCODE_WORKER_TOKEN
    if (!parsed && (!workerId || !token))
      return yield* Effect.fail(new Error("Provide an invitation link, or --coordinator with --id and --token"))

    const directory = Option.getOrUndefined(input.directory) ?? process.cwd()
    const location = parsed ? yield* Effect.tryPromise(() => local.location.get({ location: { directory } })) : undefined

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
          localUrl: endpoint.url,
          localHeaders,
          reconnect: true,
          signal: controller.signal,
          onWelcome: (info) => {
            process.stdout.write(`Connected tunnel worker ${info.workerId} to ${coordinator}.\n`)
            if (info.token) {
              process.stdout.write(
                `Reconnect token (save as REDCODE_WORKER_TOKEN for restarts): ${info.token}\n`,
              )
            }
          },
          onDisconnect: (detail) => {
            if (!controller.signal.aborted) process.stderr.write(`Tunnel disconnected (${detail}); reconnecting...\n`)
          },
        }),
      )
    } finally {
      process.off("SIGINT", stop)
      process.off("SIGTERM", stop)
    }
  }),
)
