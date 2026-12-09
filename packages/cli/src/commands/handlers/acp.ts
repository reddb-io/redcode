import { MessageTooLargeError, ndJsonStream } from "@agentclientprotocol/sdk/unstable"
import { OpenCode } from "@opencode/client/effect"
import { Service } from "@opencode/client/effect/service"
import { CrossSpawnSpawner } from "@opencode/util/cross-spawn-spawner"
import { Effect, Option } from "effect"
import { FetchHttpClient, HttpClient, HttpClientRequest } from "effect/unstable/http"
import { Writable } from "node:stream"
import { ACP } from "../../acp/agent"
import { Commands } from "../commands"
import { Runtime } from "../../framework/runtime"
import { ServerConnection } from "../../services/server-connection"

export default Runtime.handler(
  Commands.commands.acp,
  Effect.fn("cli.acp")(function* (input) {
    if (input.login) {
      const login = yield* Effect.promise(() => import("./auth/login"))
      return yield* login.default({
        target: Option.none(),
        method: Option.none(),
        answer: [],
        server: input.server,
        standalone: input.standalone,
      })
    }
    process.env.OPENCODE_CLIENT = "acp"
    const server = yield* ServerConnection.resolve({
      server: Option.getOrUndefined(input.server),
      standalone: input.standalone,
    })
    const client = yield* OpenCode.make({ baseUrl: server.endpoint.url }).pipe(
      Effect.provideServiceEffect(
        HttpClient.HttpClient,
        HttpClient.HttpClient.pipe(
          Effect.map(HttpClient.mapRequest(HttpClientRequest.setHeaders(Service.headers(server.endpoint) ?? {}))),
        ),
      ),
      Effect.provide(FetchHttpClient.layer),
    )
    const connection = yield* ACP.connect(client, ndJsonStream(Writable.toWeb(process.stdout), Bun.stdin.stream()))
    const closed = Effect.promise(() => connection.closed).pipe(
      Effect.map(() =>
        connection.signal.reason instanceof MessageTooLargeError
          ? `incoming message exceeded the ${connection.signal.reason.maxMessageBytes / 1024 / 1024} MiB limit`
          : undefined,
      ),
    )
    const failure = server.exited
      ? yield* Effect.raceFirst(
          closed,
          server.exited.pipe(
            Effect.match({
              onSuccess: (code) => `code ${code}`,
              onFailure: (error) =>
                error.cause instanceof CrossSpawnSpawner.KilledBySignal
                  ? `signal ${error.cause.signal}`
                  : error.message,
            }),
            Effect.map((reason) => `server exited unexpectedly (${reason})`),
          ),
        )
      : yield* closed
    // Exit directly: managed daemons remain running for other clients, and standalone servers end on stdin EOF.
    yield* Effect.sync(() => {
      if (failure) process.stderr.write(`redcode acp: ${failure}\n`)
      process.exit(failure ? 1 : 0)
    })
  }),
)
